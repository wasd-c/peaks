# Peaks diagnostics and privacy

This public document describes the diagnostics contract and privacy protections.
Production deployment procedures and infrastructure configuration belong in
private infrastructure documentation.

The installed app can send optional technical diagnostics. Sharing starts
**off** and can be enabled in Settings → Privacy & security → Share app diagnostics.

The payload contains only a fixed event name, public app version, platform,
allowlisted command name, success/failure, rounded duration and, for failures
and crashes, a cause from a fixed vocabulary (described below). No account,
player, match, machine, persistent installation identifier, exception text,
cookies, credentials, or local paths are collected. Events are sampled per
category per minute and held in a bounded memory-only queue. Opting out drops
the queue and aborts delivery. Development and demo builds never transmit.

`command.completed` covers the complete trusted operation, including failures
while preparing a QR image, starting the backend, or copying a result. It records
only `command`, `outcome` (`success`/`failure`), and `duration_ms` (rounded to
100 ms and capped at 300,000 ms), alongside `event`, `version` and `platform`.
Consent is captured before preparation starts; opting in later or changing
consent while an operation is running cannot retroactively include it.

A failed operation also records `error_type`: the name of a reviewed exception
class, such as `RiotClientUnavailable` or `VaultLockedError`, taken from the
backend's `ERROR_TYPES` allowlist in `diagnostic_policy.py`, or one of Electron's
own `UnsupportedRequest`, `BackendUnavailable`, `BackendStopped` and
`Unclassified`. The list is fixed in `electron/telemetryErrorTypes.ts`. The
backend picks the most specific reviewed type in the exception's cause chain;
any other type becomes `Exception` or `Unclassified`. The exception's message,
arguments and traceback are never read for this, except to recognize the fixed
cancellation text, and never leave the device.

Process events record a `reason` from fixed vocabularies only:
`backend.failed` the spawn error code (`ENOENT`, `EACCES`, `EPERM`, `EBUSY`,
otherwise `UNKNOWN`), `backend.stopped` whether Peaks was quitting (`quit`) or
the service exited cleanly (`clean`) or not (`error`), and `renderer.failed`
Electron's own reason (`crashed`, `oom`, `killed`, `launch-failed`, …).

Events are sampled per category per minute, where a category includes the
failure type or reason, so a repeated failure does not hide a different one.
Clients send these fields in `schema: 2` batches.

| Operations | Command names |
| --- | --- |
| State, activity and data | `state`, `activity`, `refresh`, `search`, `settings` |
| Accounts and Riot sessions | `add_account`, `remove_account`, `set_account_icon`, `import_session`, `connect_riot_client`, `connect_riot_qr_image`, `cancel_connection`, `sign_out_riot`, `launch_favorite_game` |
| Vault and credentials | `pin`, `lock`, `change_pin`, `reset_application`, `api_key` |
| TOTP | `enable_riot_mfa`, `prepare_totp_setup`, `confirm_totp_setup`, `cancel_totp_setup`, `copy_totp` |
| Following and sharing | `toggle_follow`, `toggle_watchlist`, `copy_match_image`, `discord_presence` |
| Updates and release history | `update_check`, `update_install`, `release_history`, `release_history_ack` |

The old names `player`, `match`, `matches`, `account`, `follow`, and `unfollow`
remain accepted for schema-1 compatibility. Reading/changing the diagnostic
preference itself is not tracked. No PIN, TOTP code, API key, session, image,
search text, account identifier or operation result is attached to these events.

Local Python diagnostics use `diagnostic_policy.py` to allow only reviewed event
names and scalar fields (fixed enums, booleans, bounded counters and HTTP status).
Unknown text, fields and values are withheld before writing to `peaks.log` or
stderr. Exceptions retain an allowlisted type, without message, traceback or
source text. Logger names are normalized, and per-account slot numbers are
withheld. Local HTTP logs omit paths as well as query strings, since either can
contain identities or credentials. Electron drains backend stderr without
duplicating arbitrary library output into its console. Local logs are not uploaded.

This remains bounded operational telemetry, not a complete crash-reporting
system: the original sampling, memory-only queue and delivery limits still apply.

The diagnostics service validates the same fixed schema a second time and
limits batch sizes and request rates. It drops any event it does not recognize
on its own, so a newer client loses only its new events, never the whole batch. It provides no API for reading stored
diagnostics. Source addresses are used in memory for rate limiting and are not
included in forwarded events. This anonymous telemetry does not authenticate
individual installations and must not be used for billing.

The diagnostics client is implemented in `electron/telemetry.ts` and communicates
with the service over HTTPS. Server deployment files are maintained separately;
they are not required to build, test or run the desktop app and are not bundled
in its installer. The app's public tests cover consent, permitted fields and
operation coverage without loading server code.
