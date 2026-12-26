sudo sysctl -w kernel.perf_event_paranoid=-1 kernel.kptr_restrict=0
sudo apt-get update -q >/dev/null; sudo apt-get install -yq linux-tools-common linux-tools-$(uname -r) >/dev/null 2>&1 || sudo apt-get install -yq linux-tools-azure
python3 ~/prof.py target/debug/solidcraft-cli 144 1 perf
ls -la /tmp/perf.data
sudo perf report -i /tmp/perf.data --children --no-inline --stdio -g none --percent-limit 1.5 2>/dev/null | cut -c1-230 | head -220
