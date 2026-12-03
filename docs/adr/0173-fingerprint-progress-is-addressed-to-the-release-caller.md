# 0173. Fingerprint progress is addressed to the release caller

Status: accepted

## Context

The Linux fingerprint client queried the privileged broker every 50 ms during a scan.
Even with no completed scan, each query reached the system bus and repeated broker
caller identification and registration lookup. The application and the installed
broker can be updated independently.

## Decision

The broker offers `ReleaseWithProgress(binding, token, request)` alongside the
existing release methods. It authenticates and admits the request through the same
path as `Release`. It sends `ReleaseProgress(request, remaining)` to the original
caller's unique D-Bus name after admission and after each completed non-match.
Progress contains no registration token or key material. Only the authenticated
method reply can carry a released key. Progress delivery is best effort and bounded.

The Linux client pins the broker's authenticated unique name for the release, subscribes
before invoking it, and accepts progress for its own request only. The existing
cancellation and late-key checks still apply. On an `UnknownMethod` reply to the new call,
the client tries the legacy `Release` and `AttemptsRemaining` path. Other errors are
reported without repeating the scan. The original calls remain available for older clients.

## Alternatives

Broadcast progress would make one user's authentication activity visible to unrelated bus
clients. Slower periodic queries would keep broker work running during silence and delay
attempt feedback. Keeping the authenticated reply and adding addressed notifications
avoids both costs without changing who authorizes release.

## Consequences

Compatible versions exchange no periodic progress requests. Fingerprint recognition,
attempt accounting, lockout and key lifetime remain with the broker. Older package
combinations retain their existing progress behavior.
