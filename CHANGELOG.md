# Changelog

All notable changes to KubeCortex AI (lensAI before 2026-12-06) are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Entries are grouped by area, not by the internal
wave plans in `docs/plans/`.

## [Unreleased]

- The repository is now `DevanshChoubey/kubecortex-ai`. Links to `DevanshChoubey/lensAI` still redirect, so the
  update check in 0.2.1 and earlier keeps working.

## 0.2.1 — 2026-12-19

Fixes for AI clients that connect over MCP, and for the update check.

### App

- Releases are published as the latest release, so the update check finds them. Only tags with a
  pre-release part, such as `v0.3.0-rc.1`, are marked as pre-releases.
- An MCP client reads `in_review` for its proposal only once the confirmation dialog can open. While the
  cluster is still being read it reads `pending`, and a proposal that closes in that time is not offered.
- `kubecortex-mcp-bridge` says when the MCP server is not running and where to start it, and names a token
  file it cannot read. It now exits with a failure, not success, when the token is refused or revoked.

## 0.2.0 — 2026-12-17

lensAI is now **KubeCortex AI**. This release adds the Delivery screens for Argo CD and Flux, an MCP
server and a handoff to your own AI command-line tool, cluster checks, Permissions, Vulnerabilities, Cost,
a Timeline and Compare. The built-in assistant is removed.

### Highlights

- **New name.** lensAI is now KubeCortex AI. Your settings, protected contexts and pasted kubeconfigs are
  copied across on the first launch. One MCP client config change may be needed; see "Upgrading from lensAI".
- **AI tools.** An MCP server for AI clients on this machine, and "Ask in your AI CLI", which opens your own
  command-line AI tool in a terminal tab with a kubeconfig for one context. A change an MCP client proposes
  goes through the same confirmation as your own click.
- **Delivery.** A Delivery home, one GitOps applications list for Argo CD and Flux, and an application page
  with a tree, changes, activity and actions.
- **Cluster checks.** Upgrade check, Best practice, Problems grouped by cause, and Certificates.
- **Insights and access.** Vulnerabilities from the Trivy Operator, Cost from OpenCost, and Permissions.
- **Timeline and Compare.** Object changes the app sees are kept for 7 days. Two objects of one kind can be
  compared side by side.
- **Usage without metrics-server.** CPU and memory come from Prometheus when metrics-server is not installed.
- **The built-in assistant is removed.** Use the MCP server or the AI CLI handoff with the AI tool you already
  use.
- **The SRE agent is in progress.** It is shown in the sidebar and Settings with an "In progress" tag, but it
  is turned off and is not part of this release.

### Upgrading from lensAI

- **lensAI is now KubeCortex AI.** The app, window titles, About, Settings, installers and docs say
  KubeCortex AI. The technical name is `kubecortex`: the program is `kubecortex`, the MCP bridge is
  `kubecortex-mcp-bridge`, the crates are `kubecortex-*`, the app id and desktop file are `kubecortex`, the
  MCP socket is `<runtime dir>/kubecortex/mcp.sock`, and environment variables are `KUBECORTEX_*`.
- **Nothing is lost on the first launch after the update.** When `<config>/kubecortex`,
  `<config>/app.kubecortex.desktop`, `<cache>/kubecortex` or `~/.kubecortex` does not exist and the
  lensAI one (`lensai`, `app.lensai.desktop`, `~/.lensai`) does, everything in it is copied across:
  `settings.toml` with its protected contexts and AI CLI tools, `settings.json`, pasted kubeconfigs, the
  Argo CD cache, the kubectl, helm and krew the toolbox installed, and anything else there. The old
  directory is left in place. A copy that fails reads the old settings in place, so no production flag
  is dropped. `LENSAI_*` environment variables are still read when the `KUBECORTEX_*` one is unset, terminal
  tabs export both `KUBECORTEX_CONTEXT` and `LENSAI_CONTEXT`, contexts added through the OIDC form
  under lensAI keep their managed sign-in, and node-shell pods left by lensAI are still found.
- **MCP client configs need one change.** A config that starts `lensai-mcp-bridge` with
  `--socket <runtime dir>/lensai/mcp.sock` stops working. Copy the client config again from Settings >
  AI tools > MCP server, or change `lensai-mcp-bridge` to `kubecortex-mcp-bridge` and `/lensai/mcp.sock`
  to `/kubecortex/mcp.sock`.
- **The field manager is now `kubecortex`** for every write the app makes. When a server-side apply
  conflicts only with fields the old `lensai` manager set, the dry run says so and the apply takes them
  over. A conflict with any other manager is reported and never forced.
- **Kept under the old name on purpose:** the extension manifest field `lensaiApiVersion`, the
  `.lensai-extension` package format, the `org.lensai.*` extension IDs and the signed catalog, and the
  `lensai.*` keys in `settings.json`, so existing extensions, signatures and settings keep working.

### Kubernetes views

- **Timeline:** events and the object changes the app has seen, newest first, in one list. Filter by
  namespace, kind, warnings only, and the last 15 minutes, hour or 6 hours. Namespaces you may not read are
  named. Changes are kept per context in the app's data folder for 7 days or 50 MiB, oldest dropped first.
  For a Secret only key names and sizes are kept, never values. Settings > This context > Saved history shows
  the retention and size, and **Clear history** asks first.
- **History in the side pane:** ReplicaSet revisions with their images, ControllerRevisions, the object's
  events, the times fields were last changed, and the saved changes above.
- **Compare:** two objects of the same kind side by side, from a list's multi-select or **Compare with** in
  the pane. Managed and noisy fields are hidden behind a toggle. Show all lines or only the differences, and
  swap the sides. Secrets are compared by key name and size only.
- **References:** pods, Deployments, StatefulSets, DaemonSets and Ingresses list the ConfigMaps, Secrets,
  ServiceAccounts and Services they name, each marked Found, Missing or Unknown. Secrets are checked by name
  only.
- **Path tab** on Services and Ingresses: each hop from the rule or route to the ready endpoints, with a
  NetworkPolicy prediction. The first broken hop is named and the hops after it say "Not checked". Live DNS,
  TCP, TLS and HTTP checks run only when you press the button, from this computer or through the API server
  proxy. No pod is created.
- **Permissions:** for a ServiceAccount, user or group, the RoleBindings and ClusterRoleBindings that apply,
  the effective rules with the binding that grants each, and flags for broad access (wildcards, cluster-wide
  Secret reads, `pods/exec`, escalate and bind, impersonate, `nodes/proxy`). **My permissions** shows what
  your own account may do in a namespace, and says when the server reports the list as incomplete.
- **Certificates:** an "All Secrets / Certificates" toggle on the Secrets screen and a Certificate section on
  TLS Secret panes. Only `tls.crt` is read, never `tls.key`. Sorted by expiry; expired certificates and those
  expiring within 30 days are marked.
- **CronJobs:** **Trigger now** creates a Job from the CronJob's template, after a server dry run.
  **Suspend** and **Resume** set `spec.suspend`.
- **Set image:** change one container's image on a workload. The confirmation describes the rollout it
  starts.
- **Evict a pod** through the eviction API, after a dry run. A PodDisruptionBudget refusal is shown as such.
- Trigger now, Suspend, Resume, Set image and Evict go through the normal confirmation and are not applied on
  a production context.
- **Helm Hooks tab:** each hook's phase, weight, delete policy and last run, with the failing hook named.
- **Logs: "Stream ended" never shows before the stream's last lines.** A line and the end arriving together
  could make one frame say the stream had ended without that line, which came a frame later. The view now
  takes the lines and the stream's state in one read.

### Delivery (Argo CD and Flux)

- **Delivery home:** one card per tool with a health bar and counts that open the list filtered, a short
  Needs attention list, recent activity across tools including Rollout pauses, and the Flux sources. A tool
  that is not installed says "Not installed" instead of showing zeros.
- **GitOps applications** (was "Argo CD applications"): Argo CD Applications and ApplicationSets and Flux
  Kustomizations and HelmReleases in one list. Summary tiles and counted facets filter it, and it sorts by
  urgency, name, project or activity. A card view and Applications, Sources and Projects modes. A "Sync
  failed" badge shows even when the sync status says Synced. A cluster with only Flux works too.
- **Sync or Reconcile on each row**, through the normal confirmation. It is off, with the reason, while the
  object is being deleted or is suspended.
- **Application page:** a header with the actions, the issues with what happened and what to do, a tree of the
  declared resources and the ReplicaSets, Jobs and Pods they own, the newest events per resource, and the
  activity with the running operation pinned. Flux pages show the revision chain.
- **Argo CD actions:** Sync with options (Prune, Dry run, Apply only, Force, Replace, Server-side apply),
  selective sync, Refresh and Hard refresh, Terminate while an operation runs, Suspend or enable auto-sync, and
  Rollback (refused while auto-sync is on). Each goes through the confirmation. A deletion in progress turns
  off Sync, Rollback and auto-sync, with the reason.
- **Health says where it comes from:** the controller's verdict, "not recorded" when Argo CD recorded none,
  and "Found by KubeCortex AI" for the app's own findings.
- **Fixed: a rollout waiting at a pause step counts as paused** on the Rollouts card.

### Metrics

- **Usage without metrics-server:** when `metrics.k8s.io` is not served but Prometheus is reachable, Overview
  Capacity and the Nodes CPU and memory columns come from node-exporter, and the Pods CPU and memory columns
  from cAdvisor. A short line names the Prometheus Service and the sample time. Nodes and pods with no series
  say "not measured", never 0. metrics-server is still used first, and the two are never mixed. The big "No
  metrics server" banner is gone.
- **Prometheus External URL:** the metrics source can be an address outside the cluster, with no auth,
  bearer, basic or AWS SigV4 (service `aps`, from a named profile or an access key). Secrets go to
  the OS keychain only; `settings.toml` keeps the address and the non-secret fields. **Test** checks typed,
  unsaved values and saves nothing.
- **Traffic** on a workload's Metrics tab: requests per second, 5xx share, p50, p95 and CPU throttling, with a
  per-pod table that names the pod that stands out. Without service mesh metrics the request tiles say why.
- **Charts on narrow cards:** the header figure moves under the title instead of over the unit, time labels no
  longer overlap, and legends wrap inside the card.

### Insights

- **Problems by cause:** Problems can group rows that share a cause (a node, a missing reference, a failing
  dependency or an owner), or show one row each. When some checks could not run, one line says how many.
- **Upgrade check:** removed APIs still in use for a target Kubernetes version, kubelet version skew,
  disruption budgets that allow no disruption, and unavailable aggregated APIs. Removals are listed up to
  v1.32, the last release the Kubernetes migration guide covers; for later targets the screen says so.
- **Best practice:** ten checks, each with its source. You can skip a check for one object. The
  results also show on Deployment, StatefulSet and DaemonSet panes.
- **Vulnerabilities:** VulnerabilityReports from the Trivy Operator, joined to the running containers, with
  Critical and High counts and the report's age. The pane lists each CVE with the package and the installed
  and fixed versions. Says so when the operator is not installed, a report is stale, or an image has no
  report.
- **Cost:** per-namespace and per-workload cost over 24 hours, 7 days or 30 days from OpenCost, through the
  API server proxy, with requested and used CPU and memory. Set the Cost source in Settings > This context.

### AI tools (MCP server, AI CLI handoff)

- **MCP server:** Settings > AI tools > MCP server starts and stops the server (off until you start it, on a
  local socket only), lists the clients with each token shown once and then masked, rotates a token, picks
  which contexts clients see, lists the tools offered and the activity log, and copies a client config.
  Exposing a production context asks first. The MCP server runs on Linux and macOS; on Windows it is not
  available and the pane says why.
- **Add an MCP client and revoke its token:** **Add a client** under Access tokens asks for a name (letters,
  digits, dots, dashes and underscores, up to 40; a name already in use is refused) and shows the new token
  once, with the client config filled in. **Revoke** asks first, then the token stops working at once and is
  deleted; a connected client is disconnected and told "token revoked", and its waiting proposal is cancelled
  and its confirmation closed, so nothing runs. Both are recorded in MCP Activity, never with the token.
- **"An AI client is connected":** while a client is connected the status bar says so with the number of
  waiting proposals, and a strip across the top names the client with **Stop server**. Stopping closes an open
  proposal's confirmation and says what was cancelled.
- **MCP proposals in the normal confirmation:** a client's delete, scale, restart, cordon, uncordon or drain
  proposal opens the same confirmation as your own click, marked "Proposed by `<client>` through MCP", with
  KubeCortex AI's own dry run and the client's words. **Later** keeps it waiting and **Decline** tells the
  client. Argo CD sync proposals use the same option names as the Sync dialog.
- **Ask in your AI CLI:** from a pod, a deployment, a Problems row or Go to, start your own command-line AI
  tool in a terminal tab with a kubeconfig holding only that context (mode 0600, deleted when the tab closes),
  an editable starter prompt and, if you want, a token for the MCP server for that tab. **Run again** reuses
  the same kubeconfig. A tool that is not on PATH gets a tab that says so; nothing is written. Not offered on
  a production context.
- **CLI tools settings:** Settings > AI tools > CLI tools keeps your tool commands in `settings.toml`.
  **Detect installed** checks PATH only, and **Remove** asks first. KubeCortex AI never downloads, installs or
  runs a tool to check it.
- **The built-in assistant is removed:** the assistant panel, its Settings pane, Ctrl+I and the model provider
  code are gone. Use the MCP server or the AI CLI handoff with the AI tool you already use. Old assistant
  settings in `settings.toml` are kept when the file is saved.
- **The SRE agent is in progress and not part of this release.** It shows in the sidebar, Go to and Settings
  with an "In progress" tag and cannot be turned on. It detects nothing and runs nothing. A saved agent setting
  is left as it is.

### App

- **No cluster rail.** Switch clusters with the sidebar card, C, Alt+1 to Alt+9, Ctrl+K or the grouped tabs.
  The sidebar shows on every screen; with no context open its card says "No cluster open" and opens the
  switcher. Settings and Theme sit at the foot of the sidebar.
- **Window buttons in a pill:** on Linux and Windows, Minimise, Maximise and Close sit together at the top
  right, and Close turns red on hover. On macOS the system buttons keep a strip at the top of the sidebar. The
  Window buttons setting is removed.
- **Toolbox screen:** the command-line tools and auth plugins the app found, with Install for a missing
  kubectl or helm, checked against its SHA-256.
- **App log screen:** the app's own log lines at INFO and above, masked, kept in memory only.
- **Update check:** Settings > Updates can check GitHub's releases once a week. It is off until you turn it on.
- **No greyed-out "later" controls.** A control the app cannot perform is not shown. Removed: Helm Install and
  Upgrade, High contrast, Watch reconnect, Reveal all keys, Backup Export and Import, and Logs Export. An
  existing `theme = "high-contrast"` setting still loads.

## 0.1.5 — 2026-12-05

- **A skeleton while an object's details are read:** the pane shows its sections as shimmering rows
  until they arrive, instead of the sentence "Reading labels, settings and the rest." After 2 s a line says
  how long the read has taken.
- **Everything an object has, in every pane:** labels, annotations, requests and limits, containers with their
  environment, mounts and probes, volumes, scheduling, conditions, endpoints and the pods behind the object. A
  section you open or close stays that way on the next object until the app quits. Values from Secrets are never
  shown, only where they come from. When some pods cannot be read, the totals say so. Custom resource
  instances, Argo CD, Flux, Rollouts, KEDA, VPA, Karpenter and External Secrets objects show their labels,
  annotations, conditions and owner too, and a Helm release has a **Details** tab.
- **Who uses a Secret or ConfigMap:** its pane names the workloads and pods that read it.
- **Side pane at half the window:** clicking a row opens its pane at about half the window in every list (it
  was a fixed 380 points). A width you drag is kept. The list beside it keeps its names and status, and
  says how many columns are hidden.
- **Long names are cut in the middle** in lists, so names that differ only at the end read apart. The whole
  name shows on hover.
- **Fixed: a table's rows no longer change height** with the kind of cell in the last column shown.

- **Fixed: no port-forward offer when the proxy gives no answer.** When the API server proxy to
  Prometheus does not answer within lensAI's 10 s limit (the API server's own "i/o timeout" can take 30 s),
  the metrics source card and the pod Metrics tab now say "No answer" and offer **Use port-forward
  instead** when your account may use `pods/portforward`, instead of a bare "Unreachable".

- **Fixed: node charts said node-exporter was missing when it was not.** The check dropped its answer about
  node-exporter on every cluster. Node CPU, memory and filesystem charts now also work where the series carry no
  `node` label, as kube-prometheus-stack scrapes them: lensAI places them by the exporter's pod.
- **Light is the default theme.** A theme you chose is kept.
- **New app icon:** a ship's helm seen through a lens, on blue.

### Actions, workload logs, copying files and debug containers

- **Actions on every kind:** Delete on the kinds in the resource lists, except Nodes, Events and custom resource
  definitions, and on custom objects from their right-click menu. Scale and Restart on StatefulSets, and Restart
  on DaemonSets. Each runs a server-side dry run and asks first. Deleting a namespace always needs its name typed.
- **Workload logs:** the logs of every pod and container of a workload in one view, with pod and container
  filters. What could not be read is named. JSON lines read as a message and its fields; **J** shows them as
  they came.
- **Pods list:** CPU and Memory columns from the metrics server. A column is resized by the edge of its header,
  and the width is remembered.
- **Copy files:** to and from a pod, over exec. A local file is never replaced without asking, and a container
  with no `tar` says so.
- **Debug containers:** add a container with a shell to a running pod, after a confirmation.
- Delete, Scale, Restart, Copy files and Debug container are not offered on a production context, and the
  assistant gets no new way to change a cluster.

### Several namespaces at once

- **Several namespaces at once:** tick one to ten namespaces and every list shows them together, with the counts
  summed. The bar names the first and counts the others; right-click a namespace to add or remove it.
- **Honest about the parts:** when one namespace is refused, has dropped or has not answered, the list names it,
  marks its rows or gives a lower bound ("7+ pods"). It is never shown as empty.
- **One checkbox:** every checkbox is now the same square one, and the box that selects every pod shows a dash when only
  some are ticked.

### Tabs, top bar and window frame

- **Tabs from several clusters:** tabs stay with the context they were opened on and sit in one strip, grouped
  by context. Choosing a tab, a group label or a cluster in the rail shows that context and closes nothing.
- **Paused contexts:** a context out of view keeps watching for 10 minutes, then pauses. It says "paused" and
  never shows as live; opening one of its tabs reads it again. Closing its last tab ends its watches.
- **One top bar:** the tabs, the namespace field, the freshness pill, search, terminal and Assistant share one
  bar. The page title row and the context chip beside the namespace field are gone.
- **Window frame:** on Linux and Windows the app draws its own window buttons (left or right, in Settings), and
  the bar moves the window. macOS keeps the system's buttons.
- **Right-click menus:** on pods and other objects, namespaces, sidebar items, tabs and clusters. "Open in new
  tab" gives an object a tab of its own; Ctrl+click (Cmd+click) and middle click do the same.
- **Look:** a rounded content sheet, rounder controls, and the hand pointer over what can be clicked.

### Layout and controls review

- **Logs:** a toolbar, and neutral container chips with a coloured dot.
- **Topology:** opens at Fit with a legend and fixed-size text, and a shorter not-ready sentence.
- **Settings:** "This context" with the app's own dropdown, Metrics source help per segment, and External URL
  tagged "later". A "Compact rows (28 px)" setting, off by default.
- **Overview:** short tiles, with Needs attention beside Capacity.
- **Dock:** context chips on the tabs, a notice when the terminal is on another context, names shortened from
  the middle, and a 24 px close button.
- **Assistant:** a conversations menu and a one-line contract.
- **Pod pane:** a More menu with Evict and Delete set apart, a back link, and Copy as kubectl. "Ask in your AI
  CLI" stays hidden until the handoff exists. A protected context has no More, Evict or Delete, and a note says
  why.
- **Metrics:** Now on one row, and the shared source line shown once.
- **Charts:** a categorical palette with no red or pink, dashed series, and 11 px ticks.
- **Namespace control:** one control in the list header. The engine's scope is one namespace or all of them, so
  the list picks one at a time.
- **Pods:** column priority, a neutral selection, stale rows, no bulk delete on protected contexts, error card
  actions, a scope-aware empty state, a delete-pending row, and the pod count in "Back to Pods (N)".
- **Sidebar:** a neutral total and a red count of what is bad (Nodes not ready, Pods not ready with the failing
  and pending split, Events warnings), shown only for a complete, live list. It folds to icons (Ctrl+B), and
  Home and Settings have no sidebar.
- **Protected contexts:** a strip across the top of the content says the context is protected. It is neutral
  (sheet fill, a lock, a bar in the context's colour), not the accent tint.
- **Status bar:** freshness only when the screen's header does not say it.
- **Hint bar:** lists only the keys that act now, including N Namespaces on the Pods list.
- **Tabs:** the close buttons have a 24 px hit area.
- **Colours:** in the dark theme the failing colour moves off pink to `#EF8A6B`, so it no longer reads as the
  accent.

## 0.1.4 — 2026-12-01

- **Prometheus history on pods.** The pod detail has a Metrics tab. "Now" comes from metrics-server, and the
  CPU, memory and restart history comes from the cluster's own Prometheus, reached through the API server
  proxy and found the first time a metrics screen opens. Charts show up to 8 series by peak and name the
  hidden ones. Gaps are drawn as gaps. Ranges are 15 m, 1 h, 6 h, 24 h and 7 d, at most 250 points.
- **Metrics source per context.** Settings → Context → Metrics source has Auto, a chosen Service, or Off,
  with one card per outcome: forbidden, can't reach the pod, auth proxy refused, wrong port, no endpoints,
  exporters missing, none found. When the control plane can't reach the pod, **Use port-forward instead**
  switches to a port-forward in one click. The choice is remembered per context, and the forward follows a
  new ready pod behind the same Service.
- **Named queries only.** The assistant and MCP can't send their own PromQL. The unused free-query
  capability is removed.
- **List filter on more screens.** Argo CD, Flux, Secrets, Helm, Scaling, KEDA, VPA, Karpenter and Secret
  sync have the shared filter. It matches only fields shown on the row. Karpenter gains a NodeClaims table,
  and Secret sync a Stores table.
- **Argo CD bulk sync.** Several applications can be synced at once, each with its own dry run bound to
  the resourceVersion shown. On a protected context bulk sync is not offered: sync each application on its
  own.
- **Keys on Namespaces.** ↓/↑ move the selection and Enter scopes to the selected namespace. Fixed: on
  Rollouts, a key pressed while the filter hid every row opened a row later. Fixed: Namespaces took list
  keys with no context open.
- **Code signing and privacy policies.** `CODE_SIGNING.md` and `PRIVACY.md` describe how releases are built
  and signed, and what lensAI sends over the network. Windows builds are not code-signed yet.
- **Smaller Linux downloads.** The Linux binaries in the `.deb` and `.tar.gz` (x86_64 and aarch64) are
  stripped of debug info. Panic backtraces still name functions; they no longer show file and line.

## 0.1.3 — 2026-11-30

- **List header.** List screens have one header row: a linked crumb where the group has a home
  screen, the title, the context and namespace chips, a filter field and the freshness state with
  the row count. A stale or disconnected list keeps its full sentence on a slim line below. Pods
  gains 58 px of table.
- **List filter.** Pods, Deployments, Nodes, Namespaces, Rollouts and the kind lists have a visible
  filter: it matches the name, and the namespace when the list spans several, and shows "N of M".
  `/` focuses it; Esc clears it, a second Esc leaves it. The text is kept per context and screen,
  and a filter that hides every row says so. Select all on Pods ticks only the rows shown. The
  namespace picker has its own filter.
- **Build attestations.** Each release file gets a GitHub-signed build provenance attestation;
  `gh attestation verify <file> --repo DevanshChoubey/lensAI` checks one.

## 0.1.2 — 2026-11-30

- **Installers.** Releases also carry a Windows setup `.exe` (Inno Setup, per-user), a `.dmg` with
  an ad hoc signed `lensAI.app` for Intel and Apple silicon, and a `.deb` for amd64 and arm64 with a
  desktop entry and icons. A release dry run now builds the branch it is started on.

## 0.1.1 — 2026-11-30

The first release with binaries built from this code for Windows, macOS (Intel and Apple Silicon) and
Linux (x86_64 and aarch64). They are not signed.

- **Local terminal guards.** The app's local terminal now runs through the cluster guards: one
  kubeconfig holding only its context, in a private directory removed when the shell ends, and
  `kubectl` and `helm` refusing the flags and `config` commands that would aim them at another
  cluster. A `kubectl` or `helm` function or alias from the rc files is removed. The terminal is
  refused on a protected context.
- **Windows terminal.** On Windows the local terminal is PowerShell with the same guards as
  functions in its start script; `cmd.exe` is refused rather than started unguarded. Arguments after
  `--` reach the tool unchecked, as on Linux and macOS.
- **Tabs.** Recently closed tabs and the empty tab bar's key hints.
- **Release workflow.** Tag pushes build and publish the five archives with `SHA256SUMS`.
- **Bumps.** jiff 1.0 (k8s-openapi still uses jiff 0.2 for its own types).
- **Docs.** `docs/USAGE.md`, a usage guide.

## 0.1.0 — 2026-11-30

First tagged release (`v0.1.0`). In short:

- The Kubernetes backend crates are in this repository, under MIT, and are developed here from rev `e46211d`.
- Time handling moved from chrono to jiff.
- CI runs on Linux (x86_64 and aarch64), Windows and macOS, and CI runs faster.
- Open source documents: contributing, security, support, governance, licensing and a usage guide.
- The srelens crate was removed.
- Production contexts are gated (rule A11), and the terminal guard bypass is fixed.
- Bumps: dirs 6 to 7 and similar 2 to 3.

The detail for this release follows.

### Added

- **Shell and objects.** Kubeconfig contexts opened on demand; Namespaces, Pods (detail, YAML, events,
  logs), Deployments, Nodes (cordon, drain), Events, Problems, Overview and a command palette. An
  object side pane opens on a single click and expands on a double click; it resizes up to 80%.
- **Other kinds.** Other workload and config kinds, custom resources, Secrets with a confirmed,
  60-second reveal, and Edit YAML that replaces an object bound to the resource version it was read at.
- **Desktop access.** Pod exec with an ordered list of shells and a typed no-shell state, a node
  shell, port forwards, a local terminal tab and a pod delete.
- **Helm.** Release history, diff, rollback and uninstall, read from Helm's storage and bound to the
  revision shown.
- **Topology.** A topology view with zoom and pan.
- **Assistant.** An assistant panel and settings, a provider transport, API keys in the OS keychain,
  and proposals that go through the same confirmation as a human's. The model is called only on a
  user action.
- **MCP and AI CLI handoff.** The MCP server and the AI CLI handoff, as engine code. They read and
  propose only.
- **Delivery and scaling engines.** Argo CD, Flux and Argo Rollouts; HPA, VPA, KEDA and Karpenter;
  External Secrets; Gateway API and admission. Engine only, with no screens yet.
- **SRE twin engine.** Types, a store and fixtures. There are no detectors for real clusters yet.
- **Demo mode.** `--demo` runs on fictional clusters, with no kubeconfig needed.
- **Live-cluster suite.** An end-to-end suite against a throwaway kind cluster (`e2e/`), run by a
  manual CI workflow.
- **Application icon.** The final icon, its window icon and its Linux desktop entry.
- **Community files.** Code of conduct, contributing guide, security policy, issue and pull request
  templates, and the licence and notice files.
- **Continuous integration.** The test matrix covers Linux (x86_64 and aarch64), Windows and macOS.
  The lint, cargo-deny, headless-crate and DCO checks run on every pull request.

### Changed

- Production contexts change only through a pull request (rule A11). A single gate in `lensai-api`
  covers the UI, the assistant and MCP; a write ends in a pull request draft or `Unsupported`.
- Turning off the production flag needs the context name typed, and is recorded in the audit log.
- The project is renamed from lens-oss to lensAI.
- Context names are shortened with a middle ellipsis, and show their display names in the status bar.
- Panels are resizable, and the tab bar and tab keys follow the UX recheck.
- Geist Medium is used for row names.

### Fixed

- Confirmations stay inside the window, and dialogs fit it.
- "Delete selected" is off on production contexts.
- The assistant reports a refused read as a partial read, and a stopped turn makes no further model call.
- Assistant proposal titles are written by the engine, and endpoint credentials are refused.
- Helm pending state, log restart notices and port-forward stop order are corrected.
- Tests and the `lensai-api` MCP session build on Windows and macOS.

### Security

- Secret values are hidden until a confirmed reveal, and hidden again after 60 seconds or on a
  context switch.
- Destructive actions name the context, namespace, kind, name and effect, and bind to the resource
  version confirmed.
- Tokens, keys and `Secret` values are kept out of logs and out of the assistant.
