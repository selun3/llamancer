"""Offline OpenAI Chat Completions fixture. Never contacts a provider or executes a tool.

Run with --self-test for the protocol regression. Otherwise, binds only loopback
on an ephemeral port and prints the endpoint for an isolated harness test.
This is intentionally NOT a general OpenAI emulator or an egress sandbox.
"""
import argparse
import http.client
import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MODEL = "llamancer-fixture/model"
TOOL_ID = "call_llamancer_fixture"
MAX_BODY = 256 * 1024


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *_):
        # Do not persist headers, prompts, URLs or arbitrary request text.
        pass

    def send_json(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/health":
            self.send_json(200, {"status": "ok"})
        elif self.path == "/v1/models":
            self.send_json(200, {"object": "list", "data": [
                {"id": MODEL, "object": "model", "created": 0, "owned_by": "fixture"}
            ]})
        else:
            self.send_json(404, {"error": {"message": "Unknown fixture endpoint"}})

    def do_POST(self):
        if self.path != "/v1/chat/completions":
            self.send_json(404, {"error": {"message": "Unknown fixture endpoint"}})
            return
        try:
            length = int(self.headers.get("Content-Length", ""))
            if not 0 < length <= MAX_BODY:
                raise ValueError()
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict):
                raise ValueError()
            if data.get("model") != MODEL:
                self.send_json(400, {"error": {"message": "Unexpected model ID"}})
                return
            messages = data.get("messages")
            if not isinstance(messages, list) or not all(isinstance(m, dict) for m in messages):
                raise ValueError()
            tools = data.get("tools", [])
            if not isinstance(tools, list):
                raise ValueError()
        except (ValueError, TypeError, OSError):
            self.send_json(400, {"error": {"message": "Invalid fixture request"}})
            return

        try:
            message, finish = self.reply(messages, tools, data.get("stream") is True)
        except ValueError as error:
            self.send_json(400, {"error": {"message": str(error)}})
            return

        base = {"id": "chatcmpl-fixture", "created": 0, "model": MODEL}
        if data.get("stream") is not True:
            self.send_json(200, {**base, "object": "chat.completion", "choices": [
                {"index": 0, "message": message, "finish_reason": finish}]})
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()

        def chunk(delta, reason=None):
            body = {**base, "object": "chat.completion.chunk", "choices": [
                {"index": 0, "delta": delta, "finish_reason": reason}]}
            self.wfile.write(("data: " + json.dumps(body) + "\n\n").encode())

        chunk({"role": "assistant"})
        if finish == "tool_calls":
            tool = message["tool_calls"][0]
            chunk({"tool_calls": [{"index": 0, "id": tool["id"], "type": "function",
                                   "function": {"name": tool["function"]["name"], "arguments": ""}}]})
            arguments = tool["function"]["arguments"]
            middle = len(arguments) // 2
            for part in (arguments[:middle], arguments[middle:]):
                chunk({"tool_calls": [{"index": 0, "function": {"arguments": part}}]})
        else:
            chunk({"content": message["content"]})
        chunk({}, finish)
        self.wfile.write(b"data: [DONE]\n\n")


    def reply(self, messages, tools, streaming):
        replies = [m for m in messages if m.get("role") == "tool"]
        if replies:
            if not any(m.get("tool_call_id") == TOOL_ID for m in replies):
                raise ValueError("Wrong tool call ID")
            message = {"role": "assistant", "content": "FIXTURE_OK"}
            finish = "stop"
        elif any(isinstance(t, dict) and isinstance(t.get("function"), dict)
                 and t["function"].get("name") == "fixture_echo" for t in tools):
            message = {"role": "assistant", "content": None, "tool_calls": [
                {"id": TOOL_ID, "type": "function", "function": {
                    "name": "fixture_echo", "arguments": '{"value":"fixture"}'}}
            ]}
            finish = "tool_calls"
        else:
            message = {"role": "assistant", "content": "FIXTURE_OK"}
            finish = "stop"
        return message, finish


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def get_request(self):
        conn, address = super().get_request()
        conn.settimeout(5)
        return conn, address


class ProtocolTests(unittest.TestCase):
    def setUp(self):
        self.server = Server(("127.0.0.1", 0), Fixture)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def request(self, method, path, payload=None):
        connection = http.client.HTTPConnection(*self.server.server_address, timeout=5)
        try:
            body = None if payload is None else json.dumps(payload)
            connection.request(method, path, body, {"Content-Type": "application/json"})
            response = connection.getresponse()
            return response.status, response.read()
        finally:
            connection.close()

    def test_exact_model_and_unknown_route(self):
        status, body = self.request("GET", "/v1/models")
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body)["data"][0]["id"], MODEL)
        self.assertEqual(self.request("POST", "/v1/chat/completions",
                                     {"model": "wrong", "messages": []})[0], 400)
        self.assertEqual(self.request("GET", "/v1/unknown")[0], 404)

    def test_stream_tool_fragments_and_followup(self):
        request = {"model": MODEL, "messages": [{"role": "user", "content": "fixture"}],
                   "tools": [{"type": "function", "function": {"name": "fixture_echo"}}],
                   "stream": True}
        status, raw = self.request("POST", "/v1/chat/completions", request)
        self.assertEqual(status, 200)
        events = [line.removeprefix("data: ") for line in raw.decode().splitlines()
                  if line.startswith("data: ")]
        self.assertEqual(events[-1], "[DONE]")
        choices = [json.loads(line)["choices"][0] for line in events[:-1]]
        calls = [call for choice in choices for call in choice["delta"].get("tool_calls", [])]
        self.assertEqual(calls[0]["id"], TOOL_ID)
        self.assertEqual(json.loads("".join(c["function"]["arguments"] for c in calls)),
                         {"value": "fixture"})
        self.assertEqual(choices[-1]["finish_reason"], "tool_calls")
        request["messages"].append({"role": "tool", "tool_call_id": TOOL_ID, "content": "fixture"})
        request["stream"] = False
        status, raw = self.request("POST", "/v1/chat/completions", request)
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(raw)["choices"][0]["message"]["content"], "FIXTURE_OK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        unittest.main(argv=["harness_fixture.py"])
    else:
        with Server(("127.0.0.1", 0), Fixture) as server:
            print(f"http://127.0.0.1:{server.server_port}/v1", flush=True)
            server.serve_forever()
