# Security Audit Of 2026-12-09: Findings For musicindex-lib

This document is advisory. It states no rule. It gives three findings of the
security audit of the publisher, the producers and the relay on 2026-12-09.
The code of each finding is in `~/build/musicindex-lib`, so that repository
owns each correction.

The audit read the musicindex-lib revisions that the publisher pins in
`Cargo.lock`. The line numbers below are for those revisions. Examine each
finding against the present `master` of musicindex-lib before a correction.

The publisher made a correction for each finding in its own code: commits
`1bbc0ae` and `9e065d3`, ADR 0050. The publisher crate `bounded-read` is an
example of a bounded HTTP body read.

## Finding 5: `musicindex-tags` Copies The Full Audio File

Severity of the audit: medium.

- Location: `tags/src/track.rs` near line 173, revision `fad5343`. The
  caller is `mixxx-now-playing/src/row_tags.rs` line 15 of the publisher.
- When the tags of a file need normalization, the library reads the full
  file into memory. Then it allocates a second buffer and copies the audio
  body into it.
- Example: an MP3 file of several GB with an ID3v2.3 tag. During the
  normalization, approximately two copies of the full file are in memory.
  The picture limits of the producer apply later, so they do not prevent
  this read.
- Precondition: a supplier gives a file that the operator plays, or a local
  user controls a library file.
- Inference: the memory can become full, and the producer stops.
- Correction that the audit proposes: normalize the tags with no copy of the
  audio body in memory. Limit the tag bytes before the allocation.

## Finding 6: The Enclosure Download Can Reach Internal HTTP Services

Severity of the audit: medium.

- Location: `fetch/src/download.rs` near line 94, revision `cd21d45`. The
  callers are `station-import/src/lib.rs` lines 338 and 372 of the publisher.
- The download accepts each `http` and `https` URL, with no check of the
  address. A redirect gets the same scheme check only.
- Example: a feed gives the enclosure URL
  `http://127.0.0.1:8000/admin/action` or
  `http://169.254.169.254/latest/meta-data/`. A public enclosure server can
  also redirect to these addresses.
- Precondition: an attacker controls a feed or an enclosure server that the
  operator imports.
- The request occurs before the audio check. The audit did not show that a
  secret goes out.
- Correction that the audit proposes: by default, refuse loopback, private
  and link-local addresses. Examine the resolved address at each redirect.
  Permit an internal source only through an explicit setting.

## Finding 7, Fetch Part: Feed Bodies And Enclosures Have No Byte Limit

Severity of the audit: medium.

- Locations: `fetch/src/reader.rs` near line 232 and `fetch/src/download.rs`
  near line 153, revision `cd21d45`.
- The feed reader collects a response body with no byte limit. The enclosure
  download writes to disk with no limit on the total size. The requests have
  a timeout.
- Example: a server sends several GB of chunked data, a compressed feed that
  expands to a very large size, or a fast enclosure that is larger than the
  free disk space.
- Precondition: an attacker controls a feed or an enclosure server that the
  operator selects.
- Inference: the memory or the disk can become full before the timeout.
- Correction that the audit proposes: apply a limit to the decoded body
  while the read occurs. Do not use `Content-Length` only. Give a limit for
  each enclosure and for the full import.
