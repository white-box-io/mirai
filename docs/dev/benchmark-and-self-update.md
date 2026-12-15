# Ideas: a startup and memory benchmark, and Windows self-update

Notes only, nothing here is built yet. Both ideas come from rscode
(https://github.com/rokartur/rscode, commit f8fa477fa15): its `port/tools/bench`
and `port/results/benchmark.md`, and its `native/crates/app/src/update*.rs`.
This folder is not shown in Mirai's in-app docs.

## 1. A startup and memory benchmark

rscode measures every app the same way, from outside, and publishes the table
with the method and raw samples. Mirai could do the same on Windows.

What to measure, per run:

- **Window:** launch until the first visible top-level window of `mirai.exe`.
- **Ready:** launch until the process tree first stays under 10% of one core
  for 2 seconds after the window shows.
- **CPU time until ready:** user plus kernel time of the whole tree.
- **Peak memory:** the largest sum of private bytes across the tree, and peak
  working set.
- **Memory at 90 s:** the same two numbers once Mirai has settled.
- **Idle CPU:** the tree's CPU from 60 to 90 seconds after launch.
- **Quit:** from closing the window until every process of the tree is gone.

How, on Windows (a small Rust tool in `tools/bench`, about a day of work):

- Start `mirai.exe` suspended inside a Job Object, then resume it. Every child
  (language servers, git, agent CLIs) joins the job, so nothing is missed.
- `QueryInformationJobObject` gives the tree's CPU time
  (`JobObjectBasicAccountingInformation`) and its peak committed memory
  (`JobObjectExtendedLimitInformation.PeakJobMemoryUsed`).
- Sample each process in the job every 250 ms with `GetProcessMemoryInfo`
  (`PrivateUsage`, `WorkingSetSize`) for the sums at one instant.
- `EnumWindows` finds the first visible window of the Mirai process.
- Quit sends `WM_CLOSE` and waits until the job has no active process.
- Open the same folder every time (a large checkout), one warm-up run, then the
  median of 5 runs. Report agent CLI processes as their own line, because they
  are not Mirai's own cost.

A cheaper first step: an in-app startup trace. With `MIRAI_STARTUP_TRACE=1`,
Mirai writes how long each stage took (process start, first frame, workspace
restored, file tree ready, first extension loaded) to its log. That shows where
startup time goes before any outside tool exists.

## 2. Windows self-update

How rscode does it on Windows: an Inno Setup user setup. The app reads a feed
30 seconds after start and then hourly, downloads the newer setup in the
background, checks its SHA-256, and "Restart to Update" runs the setup with
`/silent` and a task that starts the app again. The zip build only links to the
download.

A simpler fit for Mirai, which ships one `mirai.exe` today:

1. **Feed:** GitHub Releases for white-box-io/mirai
   (`GET /repos/white-box-io/mirai/releases/latest`). Compare the tag with
   `CARGO_PKG_VERSION`.
2. **Assets per release:** `mirai-<version>-windows-x64.zip`, its `.sha256`, and
   a signature file.
3. **Verify before installing:** the checksum catches a broken download. A
   signature (for example minisign, with the public key compiled into Mirai)
   also stops a tampered release, which a checksum stored next to it can't.
4. **Install without an installer:** Windows lets a running exe be renamed but
   not overwritten. So rename `mirai.exe` to `mirai.exe.old`, move the new exe
   into place, and ask the user to restart. The next start deletes the old one.
   This works for a copy in a user folder such as
   `%LOCALAPPDATA%\Programs\Mirai`. A copy under Program Files would need admin
   rights, so there Mirai should only link to the download.
5. **When:** a setting with Automatic, Notify only and Off. Check 30 seconds
   after start, then every few hours. Download in the background and show
   "Restart to update" in the status bar. Never restart while an agent is
   running a task.
6. **Release side:** `scripts/build.ps1 release` would also write the zip, the
   checksum and the signature, ready to attach to a GitHub release. Releases
   stay manual.

Rough size: two to three days, mostly the update state, the status bar item and
the release script. Open choice for later: keep the single exe, or move to an
installer like rscode for Start menu entries and PATH.
