Name: llamancer
Version: %{release_version}
Release: 1%{?dist}
Summary: Terminal control center for local llama.cpp inference
License: MIT
URL: https://github.com/selun3/llamancer
AutoReqProv: yes
%global debug_package %{nil}
%global __os_install_post %{nil}
%global clamp_mtime_to_source_date_epoch 1
%global use_source_date_epoch_as_buildtime 1

%description
Manage GGUF models, local llama.cpp inference, and coding agent sessions from a terminal.

%install
mkdir -p "%{buildroot}"
cp -a /package-root/usr "%{buildroot}/"

%files
%{_bindir}/llamancer
%{_docdir}/llamancer
%license %{_licensedir}/llamancer
%{_datadir}/icons/hicolor/scalable/apps/llamancer.svg
%{_prefix}/lib/systemd/user/llamancer.service
%{_mandir}/man1/llamancer.1.gz
