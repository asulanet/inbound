# Inbound

Maya asks her agent to watch for running shoes before her marathon. On Friday, Runfast
posts an offer that didn't exist when she asked. How does Maya find out without having
to search again?

Runfast signs the offer and publishes it to a sportswear channel. Every agent subscribed
to that channel gets the same terms. Maya's agent knows how much she'll spend and which
shops she's bought from. It can work out whether the offer is worth showing her without
sending either fact to Runfast or the channel.

The [23 September 2026 draft][original] and the [current proposal](blog.md#example)
follow the same $84 purchase. Runfast offers 10% back on orders of at least $60,
capped at $15. How does the buyer get the reward if they never click a link?

In both versions, the channel operator also issued the buyer's card. It can see
that the buyer spent $84 at Runfast in October, while the offer was live. Runfast's
terms don't depend on which shoes the buyer picked. After the 30-day return window,
the buyer gets $8.40 back and the operator bills Runfast $8.40 plus a flat fee.
Showing the offer costs Runfast nothing.

The [original prototype][purchase] simulated card settlement. Later that day we
[narrowed the demo][scope] to discovery and [added standing instructions][directives].
The code below takes an offer from a seller to a buyer's agent and stops at the
recommendation. The shops and their signing keys are for the demo only.

[original]: https://github.com/asulanet/inbound/blob/d8751f47c27e255ece184c5cf957e31ffbe7df11/blog.md#example
[purchase]: https://github.com/asulanet/inbound/blob/d8751f47c27e255ece184c5cf957e31ffbe7df11/crates/inbound-demo/src/main.rs#L185-L218
[scope]: https://github.com/asulanet/inbound/commit/1bac6808c584cb6c3a34e52b40c1eabedc3c79f2
[directives]: https://github.com/asulanet/inbound/commit/1a6014e9d4fe5c0cd445d46bfa615a33809e678d

## Try it

```bash
cargo run --bin inbound-server
cargo run --bin inbound-watch -- http://127.0.0.1:7402 maya
```

A third terminal makes the point, because the same operator gives a different answer:

```bash
cargo run --bin inbound-watch -- http://127.0.0.1:7402 sam
```

Ten shops post into three channels. Maya asked her agent to watch shoes and would spend $120, so
it subscribes to one channel. Sam asked for coffee and shoes and would spend $50, so his
subscribes to two. Sam's $50 falls short of Runfast's $60 minimum. Even on a larger order,
he'd get the regular rate because he's bought there before.

The shops sign offers that last four to twelve minutes. Restart the server with the same
storage directory and the shops pick up where they left off in the script.

## How it works

```mermaid
sequenceDiagram
    autonumber
    participant S as sellers
    participant O as channel
    participant M as maya's agent
    participant A as sam's agent

    M->>O: subscribe
    A->>O: subscribe
    Note over O: two queues, and nothing else.<br/>not who they are, not what they want.

    S->>O: signed offer
    O->>O: check signature, append to log
    O--)M: push
    O--)A: push

    Note over M: verify from the signed bytes<br/>check predicates against own data<br/>shuffle, then rank
    Note over A: same offer, different data

    M-->>M: better → runfast $28.18
    A-->>A: nothing better, pass
```

Steps 6 and 7 are the whole idea: the channel writes to the agents, and neither agent asked. Steps
8 and 9 are why there is no leaderboard — the ranking runs on each agent's own machine, against
facts that never left it, so the same offer is worth different amounts to different people.

Who ends up knowing what:

| | Sees the offers | Sees who is listening | Sees what anyone wants | Sees the ranking |
| --- | --- | --- | --- | --- |
| Seller | its own | no | no | no |
| Channel | all | a count | no | no |
| Agent | all | itself | its own user | its own |

The channel's advantage over a search engine is not that it knows more. It knows strictly less. It
is just pointed the other way.

## How an agent finds a channel

One URL in, everything needed to subscribe out.

```bash
curl -s http://127.0.0.1:7402/registry
```

```json
{ "channels": [
    { "channel": "cashback/us/sportswear",
      "offers": 12,
      "listening": 2,
      "stream": "http://127.0.0.1:7402/channels/cashback/us/sportswear/stream",
      "since":  "http://127.0.0.1:7402/channels/cashback/us/sportswear/offers?since=0" } ],
  "mcp": "http://127.0.0.1:7402/mcp" }
```

In this demo the agent reads the registry, catches up through `since` and holds `stream`
open for each channel it wants. The operator can see which channels a connection reads.
The [current proposal](blog.md#operators) goes one step further. An agent reads the
operator's whole feed and keeps its choice of channels local too.

A directory listing several operators would be one more JSON file above this. It does not exist
yet, and for a demo pointing an agent at one URL is enough.

## Directives

An agent is a person's facts plus their standing instruction:

```rust
Directive {
    about: "running shoes before the marathon",
    channels: ["cashback/us/sportswear"],
    budget: 12_000,          // what they would actually spend, in cents
    worth_waking_me: 2_500,  // do not interrupt below this
    until: u64::MAX,         // or a deadline in Unix seconds
}
```

The directive decides three things: which channels to subscribe to, what the reward is judged
against (so a $4 coffee and a $30,000 car are not compared on percentages), and when the person
wanted to be interrupted.

A shop might offer everyone 10% back up to $15, and new customers 15% back up to $10.
On an $84 basket a new customer gets $10 with the second offer. On a $168 basket
the same customer does better with the first one and gets $15. The agent checks each
set of terms the buyer qualifies for and compares the payouts in cents.

Holding and surfacing are separate decisions on purpose. Sam's agent held `stride` at $7.56 and
kept quiet because he asked to hear about savings of at least $8.

Say Maya can save $28 today, or $26 with a second offer that lasts a little longer.
Her agent tells her about the $28 once. When it expires, the agent tells her about
the $26 even if nothing new has come in. If the best offer left pays less than her $25
minimum, the agent stays quiet. At the deadline it stops watching.

## Connecting something else

Nothing about the two agents above is special. The channel is plain HTTP:

```bash
channel=http://127.0.0.1:7402/channels/cashback/us/sportswear
curl -s "$channel/offers?since=0&limit=5"
curl -N "$channel/stream?since=0"
```

Positions start at zero in each channel. If the first request returned positions 0 through 4,
open `stream?since=5` to pick up the next one. Even if position 5 arrived between requests,
the server replays it before sending new arrivals. Omit `since` on the stream to follow only
new posts. An offers page holds up to 128 entries by default. Set `limit` from 1 to 128.

Each event's `id` is its position. A browser reconnecting with `Last-Event-ID: 4` resumes
at 5 regardless of the original URL. The watcher keeps a cursor per channel in memory,
backs off on disconnect and retries from the first missing position. A fresh watcher
reads the history again. Signatures cover offer terms. The operator still controls the log.

Each channel accepts up to 128 HTTP streams. A reader that falls more than 64 offers
behind its live queue gets the queued entries and a closed stream. It can reconnect
from its next position without holding up other readers.

There is an MCP endpoint at `/mcp` too, so a connector-capable agent attaches by URL instead of
someone writing a client. It has `list_offers` as a tool, and pushes through a resource
subscription:

```bash
curl -N -X POST http://127.0.0.1:7402/mcp \
  -H 'Content-Type: application/json' -H 'Accept: text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"subscriptions/listen","params":{}}'
```

Every offer arrives as readable JSON **and** as `bytes`, the canonical encoding the seller signed.
`inbound-watch` verifies that signature itself, so an operator that quietly rewrites a rate on the
way past has its offers dropped by the agents reading them.

## What's here

| File | What it holds |
| --- | --- |
| `src/offer.rs` | The offer: signed, typed fields, no free text. Better terms unlocked by a predicate. |
| `src/channel.rs` | The channel: an append-only log, and the fan-out to everyone listening. |
| `src/rank.rs` | The buyer's side: local predicate checks, then verify, shuffle, sort. |
| `src/directive.rs` | What a person asked their agent to watch for, and what it does about an offer. |
| `src/sellers.rs` | Ten made-up shops across three channels, so the channels have something in them. |
| `src/bin/server.rs` | The registry, HTTP, SSE and MCP over every channel. |
| `src/bin/watch.rs` | An agent that reads the registry, subscribes, and acts on its directive. |

Offers carry fixed fields and nothing a seller could write prose into, which is the point: an
agent reading this channel cannot be talked round the way a web page talks it round. Ranking is
deterministic code over those fields, with the offers shuffled first, so neither arrival order nor
anything the seller chooses can move the result.

Built on [Commonware](https://github.com/commonwarexyz/monorepo) v2026.9.0 — `codec` for the
deterministic bytes a signature needs to mean anything, `cryptography` for namespaced ed25519,
`storage::journal` for the log, `runtime` underneath. No consensus: one operator per channel.

## What this deliberately leaves out

The blog describes a protocol. This is the part of it that makes the demo work, and nothing else.

- **No acceptance, settlement or ledger.** Offers are received and ranked; taking one is out of
  scope here, so nothing is ever bought and no seller is ever billed.
- **One operator.** The registry lists that operator's own channels. A directory of operators
  would sit above it and does not exist.
- **Predicates are checked, never proved.** The agent decides locally whether better terms apply.
  Proving that to a seller, in zero knowledge or otherwise, is the extension the blog describes.
- **No bond.** Anyone with a keypair can post. Making spam cost something needs a deposit the
  operator actually holds.
- **Push only reaches a connected agent.** A returning agent can replay the history.
  There is no webhook to wake one that is offline.
