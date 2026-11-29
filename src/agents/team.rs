//! Deterministic, local-first team control plane. No HTTP or subprocess calls.
//! Executors must enforce their own permissions and egress boundaries.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Provider {
    Local,
    OpenAi,
    Anthropic,
    Gemini,
    DeepSeek,
    Mistral,
    Xai,
    OpenRouter,
    Groq,
    Qwen,
    Custom,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Local,
    ChatCompletions,
    Responses,
    Messages,
    Gemini,
    Unspecified,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderSpec {
    pub provider: Provider,
    pub id: &'static str,
    pub protocol: Protocol,
    pub credential_env: Option<&'static str>,
}
pub const PROVIDERS: &[ProviderSpec] = &[
    ProviderSpec {
        provider: Provider::Local,
        id: "local",
        protocol: Protocol::Local,
        credential_env: None,
    },
    ProviderSpec {
        provider: Provider::OpenAi,
        id: "openai",
        protocol: Protocol::Responses,
        credential_env: Some("OPENAI_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Anthropic,
        id: "anthropic",
        protocol: Protocol::Messages,
        credential_env: Some("ANTHROPIC_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Gemini,
        id: "gemini",
        protocol: Protocol::Gemini,
        credential_env: Some("GEMINI_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::DeepSeek,
        id: "deepseek",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("DEEPSEEK_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Mistral,
        id: "mistral",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("MISTRAL_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Xai,
        id: "xai",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("XAI_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::OpenRouter,
        id: "openrouter",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("OPENROUTER_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Groq,
        id: "groq",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("GROQ_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Qwen,
        id: "qwen",
        protocol: Protocol::ChatCompletions,
        credential_env: Some("DASHSCOPE_API_KEY"),
    },
    ProviderSpec {
        provider: Provider::Custom,
        id: "custom",
        protocol: Protocol::Unspecified,
        credential_env: None,
    },
];
impl Provider {
    pub fn remote(self) -> bool {
        self != Self::Local
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Orchestrator,
    Worker,
    Reviewer,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    ReadOnly,
    WorkspaceWrite,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub role: Role,
    pub provider: Provider,
    pub model: String,
    pub permission: Permission,
    /// Upper bound supplied by a verified executor/pricing policy; not a price estimate.
    pub reserve_microusd: u64,
    pub max_output_tokens: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Solo,
    LocalTeam,
    HybridEco,
    HybridBalanced,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub agents: Vec<Agent>,
    pub budget_microusd: u64,
    pub allowed_remote: BTreeSet<Provider>,
    /// Consent to share original task and preceding agent outputs with the listed providers.
    pub share_task_and_outputs: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    InvalidPlan,
    EgressDenied,
    BudgetExceeded,
    ExecutorFailed,
    UnverifiedUsage,
    OutputLimit,
    Cancelled,
}
impl Plan {
    pub fn preset(
        preset: Preset,
        local: &str,
        remote: Option<(Provider, &str, u64)>,
    ) -> Result<Self, Failure> {
        let local_agent = |role, permission| Agent {
            role,
            provider: Provider::Local,
            model: local.into(),
            permission,
            reserve_microusd: 0,
            max_output_tokens: 4096,
        };
        let cloud = |role| -> Result<Agent, Failure> {
            let (provider, model, reserve_microusd) = remote.ok_or(Failure::InvalidPlan)?;
            if !provider.remote() || reserve_microusd == 0 {
                return Err(Failure::InvalidPlan);
            }
            Ok(Agent {
                role,
                provider,
                model: model.into(),
                permission: Permission::ReadOnly,
                reserve_microusd,
                max_output_tokens: 4096,
            })
        };
        let worker = || local_agent(Role::Worker, Permission::WorkspaceWrite);
        let reviewer = || local_agent(Role::Reviewer, Permission::ReadOnly);
        let planner = || local_agent(Role::Orchestrator, Permission::ReadOnly);
        let agents = match preset {
            Preset::Solo => vec![worker()],
            Preset::LocalTeam => vec![planner(), worker(), reviewer()],
            Preset::HybridEco => vec![planner(), worker(), cloud(Role::Reviewer)?],
            Preset::HybridBalanced => {
                vec![cloud(Role::Orchestrator)?, worker(), cloud(Role::Reviewer)?]
            }
        };
        Ok(Self {
            agents,
            budget_microusd: 0,
            allowed_remote: BTreeSet::new(),
            share_task_and_outputs: false,
        })
    }
    pub fn validate(&self) -> Result<(), Failure> {
        if self.agents.is_empty() || self.agents.len() > 3 {
            return Err(Failure::InvalidPlan);
        }
        let mut roles = BTreeSet::new();
        let mut reservation = 0u64;
        let mut previous = None;
        for agent in &self.agents {
            if !roles.insert(agent.role)
                || previous.is_some_and(|role| role >= agent.role)
                || agent.model.trim().is_empty()
                || agent.model.len() > 1024
                || agent.model.chars().any(char::is_control)
                || agent.max_output_tokens == 0
                || (agent.role != Role::Worker && agent.permission != Permission::ReadOnly)
            {
                return Err(Failure::InvalidPlan);
            }
            previous = Some(agent.role);
            if agent.provider.remote() {
                if !self.share_task_and_outputs
                    || !self.allowed_remote.contains(&agent.provider)
                    || agent.permission != Permission::ReadOnly
                {
                    return Err(Failure::EgressDenied);
                }
                if agent.reserve_microusd == 0 {
                    return Err(Failure::InvalidPlan);
                }
            } else if agent.reserve_microusd != 0 {
                return Err(Failure::InvalidPlan);
            }
            reservation = reservation
                .checked_add(agent.reserve_microusd)
                .ok_or(Failure::BudgetExceeded)?;
        }
        if !roles.contains(&Role::Worker) {
            return Err(Failure::InvalidPlan);
        }
        if reservation > self.budget_microusd {
            return Err(Failure::BudgetExceeded);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub text: String,
    pub output_tokens: u32,
    /// None means cost unknown. Remote replies must report a verified bound.
    pub billed_microusd: Option<u64>,
}
pub trait Executor {
    /// Implementations must honor role permissions, prevent fallback and enforce
    /// the reservation before making a request; this trait is not a sandbox.
    fn execute(&mut self, agent: &Agent, task: &str, prior: &[Reply]) -> Result<Reply, Failure>;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub role: Role,
    pub provider: Provider,
    pub output_tokens: u32,
    pub billed_microusd: u64,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub events: Vec<Event>,
    pub spent_microusd: u64,
    pub failure: Option<Failure>,
    pub final_text: Option<String>,
}
/// Sequential by design: a single local runtime need not load duplicate weights.
/// No implicit retries/fallbacks. Logs contain only role/provider/counters.
pub fn run(
    plan: &Plan,
    task: &str,
    executor: &mut impl Executor,
    mut cancelled: impl FnMut() -> bool,
) -> Outcome {
    let mut result = Outcome::default();
    if let Err(error) = plan.validate() {
        result.failure = Some(error);
        return result;
    }
    let mut prior = Vec::new();
    for agent in &plan.agents {
        if cancelled() {
            result.failure = Some(Failure::Cancelled);
            return result;
        }
        let reply = match executor.execute(agent, task, &prior) {
            Ok(reply) => reply,
            Err(error) => {
                result.failure = Some(error);
                return result;
            }
        };
        let billed = match reply.billed_microusd {
            Some(cost) => cost,
            None if !agent.provider.remote() => 0,
            None => {
                result.failure = Some(Failure::UnverifiedUsage);
                return result;
            }
        };
        result.spent_microusd = result.spent_microusd.saturating_add(billed);
        result.events.push(Event {
            role: agent.role,
            provider: agent.provider,
            output_tokens: reply.output_tokens,
            billed_microusd: billed,
        });
        if billed > agent.reserve_microusd || result.spent_microusd > plan.budget_microusd {
            result.failure = Some(Failure::BudgetExceeded);
            return result;
        }
        if reply.output_tokens > agent.max_output_tokens || reply.text.len() > 1024 * 1024 {
            result.failure = Some(Failure::OutputLimit);
            return result;
        }
        prior.push(reply);
    }
    result.final_text = prior.pop().map(|reply| reply.text);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mock {
        calls: Vec<Role>,
        unknown: bool,
    }
    impl Executor for Mock {
        fn execute(&mut self, agent: &Agent, _: &str, prior: &[Reply]) -> Result<Reply, Failure> {
            assert_eq!(prior.len(), self.calls.len());
            self.calls.push(agent.role);
            Ok(Reply {
                text: format!("{:?}", agent.role),
                output_tokens: 4,
                billed_microusd: if self.unknown && agent.provider.remote() {
                    None
                } else {
                    Some(agent.reserve_microusd)
                },
            })
        }
    }
    #[test]
    fn local_team_runs_in_order_without_spend() {
        let plan = Plan::preset(Preset::LocalTeam, "local-model", None).unwrap();
        let mut mock = Mock::default();
        let outcome = run(&plan, "task", &mut mock, || false);
        assert_eq!(
            mock.calls,
            vec![Role::Orchestrator, Role::Worker, Role::Reviewer]
        );
        assert_eq!(outcome.spent_microusd, 0);
        assert_eq!(outcome.final_text.as_deref(), Some("Reviewer"));
    }
    #[test]
    fn cloud_requires_explicit_scope_and_budget_before_any_call() {
        let mut plan = Plan::preset(
            Preset::HybridEco,
            "local",
            Some((Provider::Gemini, "reviewer", 50)),
        )
        .unwrap();
        let mut mock = Mock::default();
        assert_eq!(
            run(&plan, "task", &mut mock, || false).failure,
            Some(Failure::EgressDenied)
        );
        plan.share_task_and_outputs = true;
        plan.allowed_remote.insert(Provider::Gemini);
        assert_eq!(
            run(&plan, "task", &mut mock, || false).failure,
            Some(Failure::BudgetExceeded)
        );
        assert!(mock.calls.is_empty());
        plan.budget_microusd = 50;
        assert_eq!(run(&plan, "task", &mut mock, || false).spent_microusd, 50);
    }
    #[test]
    fn unknown_usage_and_cancellation_stop_without_fallback() {
        let mut plan = Plan::preset(
            Preset::HybridBalanced,
            "local",
            Some((Provider::DeepSeek, "planner", 50)),
        )
        .unwrap();
        plan.share_task_and_outputs = true;
        plan.allowed_remote.insert(Provider::DeepSeek);
        plan.budget_microusd = 100;
        let mut mock = Mock {
            unknown: true,
            ..Default::default()
        };
        assert_eq!(
            run(&plan, "task", &mut mock, || false).failure,
            Some(Failure::UnverifiedUsage)
        );
        assert_eq!(mock.calls, vec![Role::Orchestrator]);
        let mut mock = Mock::default();
        assert_eq!(
            run(&plan, "task", &mut mock, || true).failure,
            Some(Failure::Cancelled)
        );
        assert!(mock.calls.is_empty());
    }
    #[test]
    fn provider_ids_unique_and_remote_writes_refused() {
        let ids: BTreeSet<_> = PROVIDERS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PROVIDERS.len());
        let mut plan = Plan::preset(Preset::Solo, "local", None).unwrap();
        plan.agents[0].provider = Provider::OpenAi;
        plan.agents[0].reserve_microusd = 1;
        plan.allowed_remote.insert(Provider::OpenAi);
        plan.share_task_and_outputs = true;
        plan.budget_microusd = 1;
        assert_eq!(plan.validate(), Err(Failure::EgressDenied));
    }
}
