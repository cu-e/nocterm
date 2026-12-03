# Performance measurements

Use an isolated checkout and an isolated `NOCTERM_HOME`. Never install hooks in
an ordinary development checkout. The installer supports both the baseline
`AgentPanel` and the `feat/agent-chat-flow` lifecycle module. The hooks do not
ship in production; they dispatch keys only inside the benchmark window.

```sh
python3 scripts/perf/install_hooks.py /path/to/benchmark-checkout
CARGO_PROFILE_RELEASE_STRIP=none CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
cargo build --release --manifest-path /path/to/benchmark-checkout/Cargo.toml
```

Set `[local].program` in the isolated home's `config/settings.toml` to the
absolute path of `scripts/perf/shell.sh`. Compare alternating runs with identical
homes, profile overrides, window dimensions, focus, theme and compositor state.
The runner assumes a Hyprland monitor `PERF-1` actively displaying workspace 4;
it checks visibility and refuses hidden-window measurements. It does not switch
the user's active monitor or send global keystrokes. Requires Python, Hyprland
and `grim`. Each run creates a fresh directory with results, log and screenshot.
Logs and screenshots can contain private data: keep them outside the repository.

```sh
python3 scripts/perf/measure.py /path/to/nocterm --home /tmp/isolated-home \
  --mode shell --keys a,b,c,space,backspace --seconds 15 \
  --run-dir /tmp/perf-run-baseline-1
```

Add `--agent --chat` for the largest restored chat. `--mode type` measures
synthetic output, not input dispatch. CPU is a percentage of **one CPU core**.
RSS is the resident memory at the end of the measured interval. This runner
does not claim to measure frame latency or allocation counts.

Flood requires freshly instrumented binaries. It waits for an OSC title
sentinel to be consumed by the emulator (`flood-drained`), with a timeout. The
producer marker alone does not establish that queued output has been processed.
The acknowledgement measures emulator drain, not presentation of the last frame.
All waits check that the application is alive. Cleanup terminates only the
benchmark process group and preserves errors from the measurement.

By default the runner copies the home into `run-dir/home` and adjusts only that
copy's local shell command. Use `--reuse-home` only for disposable fixtures.
Fresh hooks acknowledge startup, shell readiness and internal key dispatch into
a connected, focused terminal; key counts are recorded once per second, with
identical instrumentation in each binary. `--legacy-hooks` permits older
binaries and labels their readiness as unverified.

For an explicitly authorized remote scenario, add `--ssh user@host --ssh-key
/path/to/key --ssh-tabs 1`. The hook uses Nocterm's SSH adapter, waits for a
connected session, and sends the same bounded key sequence. It creates shell
sessions and uses the existing host-key policy; it does not approve unknown
keys. Increasing `--ssh-tabs` creates additional remote terminal tabs.

## Marked Wayland traces

`analyze.py` correlates activity in an isolated compositor trace with optional
userspace CPU samples. It reports new buffer commits and their gaps, input
cadence, the most recent callback-to-commit delay and foreground leaf symbols.
These metrics describe the application and compositor protocol.

```sh
python3 scripts/perf/analyze.py /tmp/run.frames --pid "$app_pid" \
  --samples /tmp/run.samples
```

Trace lines contain monotonic seconds, an event name and two integer fields.
Use `mark WORKLOAD_ID 1` and `mark WORKLOAD_ID 0` for workload boundaries,
`buffer SURFACE_ID PID` for a commit with a newly attached buffer, and
`callback SURFACE_ID CALLBACK_ID` for a frame callback. The callback metric
assumes a single measured client on the compositor during each workload.
The optional samples are collected on the same clock and should be symbolized
with `perf script -F comm,pid,tid,time,event,ip,sym,dso`. Record userspace
`cpu-clock:u` with `--clockid mono`, and use a binary with symbols.
`--surface` overrides the default choice of the process's most active surface.

## GPU stage timings

Launch an isolated native wgpu build with `NOCTERM_GPU_TIMING=1` and INFO
logging to collect sampled timestamps from the app's GPU command encoder.
The `nocterm_gpu_timing` lines include the scene interval and, when
`present_copy=true`, the retained image copy interval. Direct and retained
frames that render the scene can be sampled. Copy-only presentations and
atlas uploads preceding the scene encoder are outside those intervals.

The diagnostic samples one in eight scene frames when its single readback
slot is available. It polls the GPU without waiting for completion. The
readback age includes time until the app polls again and is unsuitable as a
GPU latency measurement. Collect CPU and frame pacing data in separate runs
with this diagnostic disabled. The adapter must support timestamp queries in
command encoders. Pass `--gpu-log /tmp/gpu-run.app` to the trace analyzer to
append a summary of that entire GPU timing log. Use a short log for a single
workload when comparing stage distributions.

## Native operation benchmarks

Run these on an otherwise quiet host. The local command benchmark samples the
CPU time and scheduling slices of the three command workers per live process
through Linux procfs. The OpenSSH benchmark starts its own loopback server and
uses a bounded TCP proxy to add delay in each direction. It times connection,
directory listing and reads at batch sizes one and eight, and compares every
received byte with the fixture. Its timings include the proxy and server.
The directory-only OpenSSH benchmark measures three inventory shapes at each
delay and verifies every name, kind and symlink flag. It uses the same proxy.
The Explorer projection benchmark times conversion of native listing data into
rows, then derives paths and display names for 32 visible entries.
The PTY benchmark measures from input submission to acknowledgement after a
raw Unix terminal consumes 1 MiB and verifies the byte count and contents.
The release VT benchmark times column reflow over 10,000 input lines and
checks the logical text and line identities after each width sweep.
The selection benchmark measures availability, the bounded Find query and
clipboard extraction separately for three history sizes. It verifies the
query prefix and the copied text. It also measures copying 50,000 short rows
at 120, 300 and 500 columns and checks the entire clipboard payload.
The paste encoding benchmark reports p50 and p95 for UTF-8 payloads from 1 KiB
to 3.3 MB, with and without brackets, for multiline and ESC-heavy text. A
separate test verifies the large bracketed payload and its transport buffer size.
The Wayland clipboard regression fills an unread socket, then verifies that
the platform event loop delivers independent input before the receiver reads.
It also checks all bytes received after reading resumes.
The OSC observer benchmark measures plain text and sparse and dense ANSI
color updates with a known working directory. The terminal batching benchmark
measures delivery of prepared 8 KiB packets, excluding producer allocation.
Both report p50 and p95 across groups of 1,000 packets.
The line metadata benchmark feeds 6,000 lines at each of three terminal widths
and checks the terminal contents and logical line number after each run.
The VT search benchmark scans 10,000 retained matches with literal and regex
queries, both in isolation and with cursor-position requests injected between
steps. It verifies every completed count and runs regex work inline to isolate
the scan from executor scheduling.
The completed-history search fixture accumulates scan time over 60 one-row
appends to 9,000 matching lines. It alternates full scans and retained-prefix
refreshes for literal and regex queries. Each refresh checks the exact count
and the selected historical position against the current grid. The timer
excludes PTY intake, GUI work and executor scheduling.
The case-insensitive search fixture verifies match counts and positions on
ASCII and mixed-Unicode scrollback and reports the median and p95 scan time.
The theme mutation fixture serves a packaged theme over loopback HTTP, installs
and removes it in a private library, and checks the pack manifest, removed
variants and catalog size. It measures seven install/remove pairs at each
catalog size and reports the median wall time.
The settings snapshot benchmark times 500 copies of a loaded document at
each of three sizes, excluding TOML parsing and file writes.
The settings publication benchmark reports twelve durable saves at each size
for both unknown values and comment-heavy files. It verifies the original
unowned text and reloads the final edited section. Set `TMPDIR` to a directory
on the filesystem you want to measure.
The choice picker benchmark types a query one character at a time through the
GUI test window, renders each result, and confirms a value from 1,800 choices.
The agent benchmark drives 120 updates into a visible Markdown row and checks
the final transcript bytes. It uses a local test provider and the GUI test
window.
The monitor benchmark measures batches of Linux frames with aggregate CPU and
memory, then with 12, 128 and 512 additional per-core rows. It verifies the
parsed counters through the watch and reports the median time per frame.
The full Linux report benchmark times network counters and duplicate mount
rows at two sizes and checks the resulting counters and retained mount count.
The native Linux collection benchmark compares 256 CPU and memory samples
with and without network counters and verifies the returned metrics.
The native thermal benchmark measures 32 temperature-only reports and counts
decoded readings from the available Linux sensors.
The Monitor details benchmark fills 600 history samples in a GPUI test window
and times 40 detail frames for each of the 12- and 512-core fixtures.
The monitor recovery fixture measures collector launches during three minutes of
virtual time for an outage from startup and for one after successful collection.
The Snippets benchmark filters 1,500 entries with title, body and Unicode
queries and verifies the resulting counts and the unique match.
The Workspaces benchmark uses 256 saved entries in the GUI test window. It
times 30 wheel events and 11 search edits separately, then verifies the unique
directory match.
The workspace tab benchmark reports median and p95 latency for 301 tab
activations and explicit draws in a GPUI test window. It checks the active item
and focus after each activation. Run at 16, 96 and 256 tabs with and without
`NOCTERM_PROFILE_GROUPED_TABS`. The test window has no GPU presentation path.
The Keymap benchmark types a query through the GUI test window with 260
additional bindings and verifies the resulting editable shortcut rows.
The separate Keymap merge benchmark measures defaults and user overrides at
64, 260 and 1,024 effective bindings and checks the resulting precedence.
The Vault benchmark drives a broad nine-character search through the rendered
Credentials tab with 512 synthetic records, then finds one record by server.
The image codec benchmark times native validation and PNG preview generation
for three RGBA source sizes and verifies original bytes, preview size and alpha.
The connections benchmark uses 4,096 synthetic saved profiles and times grouped
search, retaining a committed publication and updating endpoint authority.
The replication service benchmark times an empty reconciliation and a single
incoming edit with 32, 512 and 4,096 already agreed profiles. Its local replica
and persistence writer are in memory. The live feed benchmark uses a dedicated
Hub account with two devices and 512 synthetic profiles. It checks pagination,
empty reads and an incoming edit over pinned TLS, then removes the profiles.
The first-replication benchmark imports 32, 256 and 512 profiles. It uses an
in-memory mirror and a file-backed control with the revisioned TOML writer.
Set `TMPDIR` to a directory on the filesystem you want to measure.
The detach benchmark starts with 32, 512 and 4,096 agreed profiles. It measures
the in-memory clear and checks that it removes the agreement and sends no writes.
The large-fields benchmark imports 32, 128 and 256 new profiles with 48 KiB
descriptions and verifies the accepted local contents.

```sh
cargo test --locked -p nocterm-local --lib idle_native_commands_benchmark \
  -- --ignored --nocapture
cargo test --locked -p nocterm-local --lib measure_native_command_exit_with_inherited_pipes \
  -- --ignored --nocapture
cargo test --locked -p nocterm-local --lib measure_large_input_delivery_to_a_native_pty \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-vt --lib measure_column_reflow_with_scrollback \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-vt --test selection_cost \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --test paste_cost \
  -- --ignored --nocapture --test-threads=1
cargo test --locked -p gpui-pre-linux --lib input_dispatches_before_the_clipboard_reader_resumes
cargo test --release --locked -p nocterm-vt --lib measure_first_scrollback_growth \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --lib measure_shell_observation_during_output \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --lib measure_line_metadata_during_continuous_output \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --lib search_device_queries_profile \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --lib measure_completed_history_refresh \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-vt --lib measure_case_insensitive_scrollback \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-themes-registry --lib measure_install_and_remove_with_large_catalog \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-ui --lib measure_appearance_scroll_with_large_theme_catalog \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-ui --lib measure_appearance_picker_settings_publications \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-plugin-net --lib measure_plugin_http_body_reads \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-plugin-abi --lib measure_encoding_http_response_limits \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-terminal --lib measure_batching_complete_terminal_output_packets \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-settings --lib measure_settings_snapshot_clones \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-settings --lib measure_settings_publication_with_unowned_tables \
  -- --ignored --nocapture
cargo test --locked -p nocterm-ui --lib measure_choice_picker_filtering \
  -- --ignored --nocapture
cargo test --locked -p nocterm-agent --lib measure_visible_markdown_stream \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-monitor --lib host_frame_decoding_benchmark \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-monitor --lib full_linux_report_benchmark \
  -- --ignored --nocapture
cargo test --locked -p nocterm-monitor --lib measure_linux_monitor_collecting_frames \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-monitor --lib measure_linux_monitor_collecting_temperatures \
  -- --ignored --nocapture
cargo test --locked -p nocterm-monitor-ui --lib measure_dense_monitor_details \
  -- --ignored --nocapture
cargo test --locked -p nocterm-monitor-service --lib measure_monitor_retry_attempts \
  -- --ignored --nocapture
cargo test --locked -p nocterm-containers-ui --lib measure_scrolling_a_large_container_list \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-containers --test listing_performance \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-snippets --lib search_large_library_benchmark \
  -- --ignored --nocapture
cargo test --locked -p nocterm-projects --lib measure_workspace_catalog_scroll_and_search \
  -- --ignored --nocapture
NOCTERM_PROFILE_TAB_COUNT=96 NOCTERM_PROFILE_GROUPED_TABS=1 \
  cargo test --release --locked -p nocterm-workspace --lib measure_activation_and_draw_in_large_tab_bars \
  -- --ignored --nocapture --test-threads=1
NOCTERM_PROFILE_TAB_COUNT=96 \
  cargo test --release --locked -p nocterm-workspace --lib measure_closing_tab_batches_and_releasing_focus \
  -- --ignored --nocapture --test-threads=1
NOCTERM_PROFILE_TAB_COUNT=96 \
  cargo test --release --locked -p nocterm-workspace --lib measure_closing_a_large_tab_group \
  -- --ignored --nocapture --test-threads=1
NOCTERM_PROFILE_TAB_COUNT=96 \
  cargo test --release --locked -p nocterm-workspace --lib measure_close_others_in_two_dense_panes \
  -- --ignored --nocapture --test-threads=1
NOCTERM_PROFILE_CATALOG_COUNT=4096 NOCTERM_PROFILE_SESSION_COUNT=16 \
  cargo test --release --locked -p nocterm-connections --lib measure_saved_session_reprojection \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-projects --lib measure_filtering_and_scrolling_a_large_container_inventory \
  -- --ignored --nocapture --test-threads=1
cargo test --locked -p nocterm-keymap-ui --lib measure_expanded_keymap_filtering \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-keymap --lib measure_large_keymap_merge \
  -- --ignored --nocapture
cargo test --locked -p nocterm-vault-ui --lib measure_search_in_large_credentials_tab \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-hub-io --lib measure_hub_vault_credential_reads \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-hub-io --lib measure_hub_latency_during_parallel_vault_reads \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-vault-store --test worker_idle \
  -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p nocterm-image-codec --lib measure_native_image_validation_and_preview \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-model --lib measure_large_connection_catalog_operations \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-model --lib measure_cloning_a_catalog_with_large_profile_fields \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-store --lib measure_steady_profile_replication_rounds \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-store --lib measure_first_profile_replication \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-store --lib measure_profile_replication_detach \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-connections-store --lib measure_replication_with_large_profile_fields \
  -- --ignored --nocapture
NOCTERM_REQUIRE_HUB=1 cargo test --release --locked -p nocterm-hub-io --test hub \
  measure_live_profile_feed -- --ignored --nocapture
NOCTERM_REQUIRE_SSHD=1 cargo test --locked -p nocterm-ssh --test sshd \
  sftp_read_and_listing_at_controlled_latency -- --ignored --nocapture
NOCTERM_REQUIRE_SSHD=1 cargo test --release --locked -p nocterm-ssh --test sshd \
  sftp_directory_pages_and_links_at_controlled_latency -- --ignored --nocapture
NOCTERM_REQUIRE_SSHD=1 cargo test --release --locked -p nocterm-ssh --test sshd \
  terminal_echo_during_batched_file_transfers -- --ignored --nocapture
NOCTERM_REQUIRE_SSHD=1 cargo test --release --locked -p nocterm-ssh --test sshd \
  parallel_ssh_logins_with_a_large_known_hosts_file -- --ignored --nocapture
cargo test --release --locked -p nocterm-files --lib measure_dense_local_listing_projection \
  -- --ignored --nocapture
cargo test --release --locked -p nocterm-plugin-view --lib \
  measure_changed_and_equal_plugin_view_handoffs -- --ignored --nocapture
cargo test --release --locked -p nocterm-plugin-api --lib \
  measure_guest_text_validation -- --ignored --nocapture
cargo test --release --locked -p nocterm-plugin-wasm --lib \
  measure_decoding_guest_render_replies -- --ignored --nocapture
cargo test --release --locked -p nocterm-plugin-abi --lib \
  measure_encoding_with_host_owned_or_borrowed_storage -- --ignored --nocapture
cargo test --locked -p nocterm --bin nocterm \
  measure_guest_refreshes_per_foreground_turn -- --ignored --nocapture
```

The dock close fixture measures batches of four grouped tabs and reports median
and p95 close latency. After each batch it draws the shell and checks that every
closed tab's weak focus handle has expired. Use 16, 96 or 256 tabs to compare
sizes. This test window measures CPU-side close operations.
The Close Group fixture times one command against a single group at each
size. Nine fresh windows verify the final active item and focus, and verify
that the closed focus handles expire. Setup runs outside the command timer.

The host storage fixture compares a per-call storage copy with borrowing the
installed map, followed by ABI encoding in both cases. It checks identical
encoded bytes and reports medians and p95 for 0, 128 and 512 stored entries.

The Hub vault fixture seeds 32 and 1,024 encrypted credentials through the real
codec, warms the cache, and reports separate list and get latencies through the
vault port with its test server offline. It verifies metadata and escaped key text.
The parallel fixture uses 4,096 encrypted records and a two-worker runtime. It
reports list, single-record read, and worker dispatch latency with up to four
overlapping lists and verifies every result. Its online control uses the same
in-memory server.

The widget refresh fixture counts how many of 16 simultaneously due guest calls
run per foreground turn and verifies delivery of every refresh. It uses a
scripted runtime and a virtual clock. Measure native input and GPU costs separately.

The plugin view fixture reports median and p95 handoff latency for changed and equal
trees of 8, 64 and 256 nodes. It starts after host validation and includes the
renderer accepting the tree. WASM execution and frame rendering need a native run.

The guest text fixture measures the consuming validation of printable ASCII,
mixed Unicode, control-heavy text and multiline code. It checks the accepted
nodes against the full sanitization and truncation result outside the timer.

The SSH mixed workload drives terminal round trips during concurrent uploads
and downloads on a single connection, with direct loopback and added network
latency. It verifies each transferred byte and includes only echo requests
sent while both transfer groups are outstanding in the loaded report.

The WASM guest reply fixture reports warm render call latency for small and
dense synthetic replies, including memory access, decoding and reply ownership.

The container filesystem fixture measures NUL-delimited directory listing
through the public RemoteFs adapter and its actor, with a scripted command
transport. It verifies entry order and metadata outside the operation timer.
Use 32, 4096 or 100000 entries; real engine execution and GPU costs are not
included.

```sh
NOCTERM_PROFILE_DIRECTORY_COUNT=4096 cargo test --release --locked -p nocterm-project-container-fs --lib \
  measure_container_directory_listing -- --ignored --nocapture --test-threads=1
```

The container download fixture transfers seven 8 MiB payloads through the
public RemoteFs adapter, including its producer and actor. It checks the exact
bytes, read bounds and EOF. Use 16384/32768 for typical local output/reads or
262144/777 for partial-read stress. The scripted transport excludes real engine
and network cost.

```sh
NOCTERM_PROFILE_OUTPUT_SIZE=16384 NOCTERM_PROFILE_READ_SIZE=32768 \
  cargo test --release --locked -p nocterm-project-container-fs --lib \
  measure_container_download -- --ignored --nocapture --test-threads=1
```

The installed plugin package fixture measures 51 warm private-file loads of
an inert code package with a manifest and padding. Each load verifies that
the returned bytes and computed hash match the installed package. Use 1024,
262144 or 2097152 bytes. The fixture does not execute a guest.

```sh
NOCTERM_PROFILE_PACKAGE_BYTES=2097152 cargo test --release --locked -p nocterm-plugin-packages --lib \
  measure_installed_package_load -- --ignored --nocapture --test-threads=1
```

The agent directory fixture measures batches of 64 profile and 64 direct
agent lookups through the current settings service. Configure 0, 32 or 512
local overrides and optionally 128 synthetic hub launches; no agent launches.
It checks the returned built-in profile and source. GPU rendering is excluded.

```sh
NOCTERM_PROFILE_AGENT_COUNT=512 NOCTERM_PROFILE_HUB_AGENT_COUNT=0 \
  cargo test --release --locked -p nocterm-agent-directory --lib \
  measure_agent_directory_lookup -- --ignored --nocapture --test-threads=1
```

The composed Settings fixture measures construction and AI-page selection in
seven fresh GPUI test windows with 0, 32 or 512 configured agents. It verifies
that the AI page and agent headers are reachable without opening details. This
isolates CPU-side layout and state work; it does not measure GPU execution.

```sh
NOCTERM_PROFILE_AGENT_COUNT=512 cargo test --release --locked -p nocterm --bin nocterm \
  measure_ai_settings_page -- --ignored --nocapture --test-threads=1
```

The dense default-agent picker fixture opens the real Settings selector and
searches for the last of 512 custom agents seven times. It verifies the selected
ID after each search. Its opening and search timings include the composed page
and dialog rendering, not physical presentation or GPU activity.

```sh
cargo test --release --locked -p nocterm --bin nocterm \
  measure_default_agent_picker -- --ignored --nocapture --test-threads=1
```

The dense agent settings scrolling fixture uses 64 wheel events in a 1100×1100
GPUI test window with 512 custom agents. It verifies that the first row leaves
the viewport and that the last row and add form remain reachable. It measures
CPU-side interaction and layout, not hardware presentation.

```sh
cargo test --release --locked -p nocterm --bin nocterm \
  measure_dense_agent_scrolling -- --ignored --nocapture --test-threads=1
```

The registered-settings fixture builds a typed collection of 0, 32 or 512
synthetic agent settings, measuring seven batches of 128 document clones and
128 clone/edit/compare operations on an unrelated section. The service fixture
uses actual in-memory checked settings receipts with a large local-shell
environment and verifies all revisions and the unchanged environment. These
isolate CPU and memory work; neither fixture measures filesystem writes.

```sh
NOCTERM_PROFILE_TYPED_ROWS=512 cargo test --release --locked -p nocterm-settings --lib \
  measure_registered_settings_snapshots -- --ignored --nocapture --test-threads=1
NOCTERM_PROFILE_TYPED_ROWS=512 cargo test --release --locked -p nocterm-store --lib \
  measure_unrelated_settings_publication -- --ignored --nocapture --test-threads=1
```
