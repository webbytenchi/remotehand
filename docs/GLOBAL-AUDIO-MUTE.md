# Global audio mute (v1.4.1 candidate)

Issue #37. A host-owned speaker button beside Settings controls native WebView audio for the main window and all detached windows, including new popouts. Windows uses WebView2 ICoreWebView2_8::SetIsMuted; Linux uses WebKitGTK set_is_muted. Browser preview is not supported. The preference is stored separately in portable data/config/global-audio.json, defaults to unmuted, and is independent of appearance resets. Individual media volume and plugin settings are not rewritten; playback and game/monitor state continue. Failed toggles report an error and attempt rollback.

Dockview creates a hidden about:blank WebView before navigating and mounting the detached panel. Native mute is reapplied after page load and the native reveal command awaits a fresh application of the current shared mute state before showing the ready popout on Windows/Linux. If the reveal-time callback fails, the command reports an error rather than showing an incorrectly muted window. Initial reapplication alone did not resolve the reported fresh-popout audio leak. Windows diagnostic readings showed IsMuted=true before and during audible playback; a manual false-to-true toggle after playback began restored silence. The Windows ready/reveal callback now tries a fresh false-to-true native transition when global mute is already enabled, before the hidden popout is revealed. The Windows operator confirmed this transition fixes the reported Compute Engine first-play leak in candidate b083dcd. Temporary tracing has been removed from the subsequent cleanup candidate; the same scenario must be retested. An autoplaying hidden panel could briefly become audible during the transition; autoplay behavior and broader platform coverage remain unverified.

The inspected Arcade, System Monitor and Target Monitor audio producers use HTML media or Web Audio. Core-level WebView mute covers these paths without plugin changes, subject to live verification. This mechanism does not control arbitrary native audio emitted by a plugin executable, OS notifications, or external programs. Audit further native producers before claiming complete audio coverage; future native producers need an explicit host mute contract. No OS-wide audio changes.

## Acceptance before release

- Compile with cargo check --locked, frontend build/tests, then a Tauri build; run Rust tests if the Windows test harness launches.
- Toggle with Arcade audio playing, verify silence immediately and sound restoration, both main and popout.
- Regression: mute globally while Arcade is docked, detach Arcade, then start Compute Engine from the detached Arcade home without touching the master mute button. Verify silence from the start; unmute, then mute again. Repeat with another newly created popout and after restarting while muted.
- Test monitor beep and media alert paths, check visual notifications/history continue; verify individual plugin audio options are unchanged.
- Restart while muted, verify button and audio remain muted. Unmute and restart again. Reset appearance without changing mute.
- Verify independent Windows application playback remains unchanged. Test Linux build/runtime separately before claiming Linux acceptance.

Do not publish or bump release metadata until operator acceptance and approval.
