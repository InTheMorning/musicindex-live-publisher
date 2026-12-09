# Audit Fix 012 — Fetch Limits In The HLS Dump Script

Status: Done - 2026-12-09. The main session ran the checks. A mutation check proved that the scheme and variant tests fail without their guards.

This task corrects finding 8 of the security audit of 2026-12-09. It is a
defect correction in one operator script, so it has no ADR.

Operator choice: the script continues to accept a private address or
`localhost`. It is a diagnostic tool, and the operator selects the station.
A check of a test station on a private network needs these addresses.

## Goal

`scripts/hls_id3_dump.py` reads a playlist URL and the URLs in that playlist.
A playlist that is not trusted must not make the script do these things:

- Read a local file through a `file:` URL, or use any scheme other than
  `http` and `https`.
- Read a body of unlimited size into memory.
- Follow variant playlists without a limit, or in a loop.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| HLS ID3 reader | extend | `scripts/hls_id3_dump.py` | Change `fetch` and `segment_urls`. The TS and ID3 parsers do not change. |

## Files To Read

- `scripts/hls_id3_dump.py`, all of it.

## Files To Change

- `scripts/hls_id3_dump.py`.
- `scripts/test_hls_id3_dump.py` (new). It is a test of the script with
  `unittest` and a local `http.server` in the same process.

## Rules

- Use only the Python standard library, as now.
- Before each request, refuse a URL whose scheme is not `http` or `https`.
  This includes the playlist argument, each variant URL and each segment URL.
- Make the requests with an opener that has handlers for `http` and `https`
  only. Use `urllib.request.OpenerDirector` with `HTTPHandler`,
  `HTTPSHandler`, `HTTPDefaultErrorHandler`, `HTTPErrorProcessor` and a
  redirect handler. Do not use `build_opener` or `urlopen`, because they add
  the `file` and `ftp` handlers. The redirect handler refuses a redirect to a
  scheme other than `http` or `https`.
- Read each body with a byte limit. Read at most the limit plus one byte, and
  refuse the body when it is longer than the limit. Do not trust
  `Content-Length`. The limits are module constants:
  - `MAX_PLAYLIST_BYTES = 1 * 1024 * 1024`
  - `MAX_SEGMENT_BYTES = 16 * 1024 * 1024`
- Follow at most one variant playlist: a master playlist can point to a
  media playlist, and a media playlist cannot point to a further playlist.
  Keep a set of the playlist URLs that the script read, and refuse a URL that
  is already in the set.
- For each refusal, write one line to standard error that names the URL and
  the cause, and exit with status 2. Status 2 already means "the script could
  not do the check". Do not change the meaning of status 0 or 1.
- Keep the timeout of 20 seconds and the `User-Agent` header.
- Update the module docstring: add one paragraph that gives the schemes, the
  two limits and the variant limit.
- Change no other behavior.

## Acceptance Criteria

All criteria are mechanical. `scripts/test_hls_id3_dump.py` proves each of
them.

1. A playlist URL with the scheme `file` gives exit 2 and makes no read.
2. A media playlist that lists a `file:///etc/hostname` segment gives exit 2.
3. A redirect from the local server to a `file:` URL gives exit 2.
4. A playlist body of `MAX_PLAYLIST_BYTES + 1` bytes gives exit 2. The test
   can make the limit smaller through the module constant.
5. A segment body above `MAX_SEGMENT_BYTES` gives exit 2, with the same
   method.
6. A master playlist that points to a second master playlist gives exit 2.
7. A master playlist that points to itself gives exit 2.
8. A master playlist that points to a media playlist with one valid segment
   still gives the present output and exit 0.

## Checks

```bash
python3 -I scripts/test_hls_id3_dump.py -v
python3 -I -m py_compile scripts/hls_id3_dump.py
```

## Delegate Rules

- Do not commit. Leave the change in the working tree and report it. The
  main session reads the diff, runs the checks and makes the commit.
- Write each comment and the docstring in Simplified Technical English. The
  skill is `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Change no file outside "Files To Change".
