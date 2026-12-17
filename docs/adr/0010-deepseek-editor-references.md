# ADR-0010: DeepSeek and visual references in the editor

- Status: Accepted
- Date: 2026-12-17

## Context

Designers asked to test the AI editor with a DeepSeek account and use local
images and video as references. [ADR-0009](0009-ai-agent.md) keeps the editable
document and draft transaction in the browser and uses a Node gateway for
provider requests.

## Decision

The editor offers the offline planner, DeepSeek Flash and DeepSeek V4 Pro.
Flash accepts inline image inputs. V4 Pro is available for text prompts.
The browser checks JPEG, PNG and video source dimensions before decoding
frames, then downsizes references to JPEGs no larger than 512 pixels on either
side. Still images can be selected with the file picker or pasted into the
prompt. The browser requests a resized bitmap for large screenshots. Source
limits are 48 megapixels for still images and 16 megapixels for video. An
attached video contributes four timestamped frames. The gateway accepts at most five reference frames and caps the request at 1 MiB.
The original media remains in the browser, and the draft uses the same Rust
tools and Accept/Reject controls as the offline editor.

The user can explicitly save a DeepSeek key in the editor origin's browser
storage. This storage is plaintext and specific to the browser profile. The
client sends the key only to a loopback gateway when generating a draft.
The gateway's separate credential route requires the configured loopback
editor origin and live opt-in. The key is used in the upstream authorization
header and is excluded from tool results and run logs. The upstream endpoint
is fixed and redirects are rejected. The gateway does not persist credentials.

The adapter uses the stateless Responses API. It feeds tool results back with
their original call IDs. If DeepSeek proposes several tools in one response,
the gateway serializes them under its existing run budget. DeepSeek draft
commands cannot duplicate subtrees until shared copy expansion limits can
be enforced over the whole browser transaction.

## Consequences

Video supplies visual samples and timing context. Audio and frames between
samples are outside this path. Model output is an editable vbie draft and
does not add reference assets to the document or change the export format.
The offline draft path stays usable without an account.
