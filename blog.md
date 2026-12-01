# Inbound: untrusted incoming communication for agents

Draft

## Introduction

Instinct's [Trusted Person network](https://x.com/noahrshinn/status/2097794967574028448) is an early example of letting your agent talk to other people's agents and settle the back-and-forth of getting people together. However, your agent speaks only to agents belonging to the people closest to you. Keeping the trusted set of agents closed has a few benefits: it prevents your agent from being prompt-injected or manipulated, and it keeps token costs from blowing up due to persistent communication between a large number of agents. Commerce is heading the same way: Muse and Walmart [are launching](https://a16z.com/welcome-to-the-b2a-economy-how-agents-buy/) an agent-to-agent channel, a closed line between one shopping agent and one retailer.

However, untrusted communication between agents or between your agent and people is (in our opinion) a much more interesting problem. How do we allow our agent to be safely spoken to by someone it has every reason to distrust?

A closed network handles untrusted communication by blocking it. Inbound lets it in through a fixed format, so the trust boundary shifts from *who is speaking* to *what can be said*. It borrows the idea behind a parameterized query, which doesn't ask who typed into the form and leaves no place where data can become a command. The borrowing has a limit: models ["perceive the source of text from how it sounds, not its labeled role"](https://arxiv.org/abs/2603.12277), so a model cannot hold a boundary on who is speaking. A fixed format protects an agent only while ordinary code does the reading. Code checks every field against its type, and the model is handed numbers and keys, never a seller's words.

In this post, we outline a simple implementation of a system we're calling "Inbound" that lets an agent receive incoming messages when it wants them.

## Web search

Today, an agent uses web search to read information from sources it doesn't know or trust. When the user asks for a used car under $50,000, the agent goes out, reads pages with car sales offers, and comes back with a view. This is already untrusted incoming communication.

However, a search is a snapshot of the internet at one moment, and the person buying might be okay waiting three weeks before they pull the trigger on the car. Offers may show up, expire or get updated during this period. An agent that tells you to buy today, when the price drops next week, isn't working for you.

The workaround for a snapshot is to keep taking them. Poll every hour, stack up snapshots, diff them. Hourly for three weeks is 504 searches, each a fresh read of mostly the same pages.

Then there's the web itself, which in its current form was designed for humans and somewhat repurposed for agents. Worse, a page can even manipulate the agent reading it. [Reword a product description](https://arxiv.org/abs/2508.02630) and agents pick it more often; [plant the right text](https://arxiv.org/abs/2510.25779) and, in a simulated marketplace, they can be hijacked outright.

None of this is an argument against search. It is the right tool for a question. It is the wrong tool for a standing interest.

## Ads and the first link

For the longest time, Google has been the front door to the internet. When a user wants to get somewhere, they query Google, Google gives them a result, and then they get to where they want to go.

This puts Google in a position of extreme power. Google monetizes this power through ads. Humans tend to read the Google results page top down and stop as soon as they reach an acceptable result.

It's tempting to say a good agent wouldn't stop early, but today's agents have a version of the same problem: the study linked above finds shopping agents favor certain positions on the page, and which positions changes between model versions. Making the model read every listing isn't the fix either, since that costs the same tokens and time as polling. The fix is to stop making the model do the reading. If offers arrive as small typed records, ordinary code can compare all of them and the model sees only the few that survive. Position stops being for sale when the thing doing the ranking doesn't look at position.

So untrusted, targeted communication is valuable, and ads on web search are one form of it. With agents becoming the primary users of the internet, the question becomes: can we do better than ads, or at least pass more of their value on to consumers?

## Inbound

Inbound is a way for a business to put an offer in front of someone's agent without going through a search engine. This post covers one case: a user buys something through their agent, and the agent becomes the intermediary between the user and the business they'd like to buy from. The agent finds and weighs offers; the user decides and pays.

Technically, Inbound is a protocol in which **operators** run **channels**, each a named topic. **Sellers** are the businesses: they post **offers** into the channels that fit what they sell. An agent subscribes to an operator and receives what is posted to all of its channels. It then ranks the offers in the channels its user cares about and presents a subset to the user. A seller doesn't need to know who is subscribed or how its offers will be ranked.

<!-- DIAGRAM (animated SVG): Offers travel to the agent. Shows: several sellers on the left, one operator in the middle running a few named channels, and on the right several agents subscribed to that operator, each with its user behind it. Animates: (1) sellers post offers into different channels; (2) the operator pushes every new offer to every subscribed agent, so all agents receive the same offers; (3) inside each agent, the offers in the channels its user cares about are ranked and the rest are set aside; (4) each agent presents a small subset to its user, and nothing about the user flows back toward the sellers. Purpose: the reader sees who the four parties are, that offers move toward the user, and that the choosing happens inside the agent, so a seller posts without knowing who is subscribed or how its offer will be ranked. -->

For the user, the agent holds a standing interest and offers keep arriving against it. Instead of taking a one-time snapshot, the agent compares all of them, so it has a better-informed view of what to buy. The agent can still run a web search, so inbound offers can only add to what search finds. And the agent says nothing about its user to find them: the offers travel to the agent, every agent gets the same ones, and the choosing happens where the user's facts already are.

For the seller, an offer is shown only to a user whose agent judged it worth their attention, and nothing is owed to the operator until a sale happens. A sale is a purchase from the seller that meets the offer's terms and is not returned within the returns window. The definition does not ask whether an agent showed the user the offer, so the seller also pays for a matching purchase that no agent prompted.

## Channels

A channel is a named topic, something like `cars/ev/us`. Sellers post into it, agents read from it.

The reverse arrangement, where the buyer broadcasts an intent to buy, isn't new. Crypto already works this way: you publish the trade you want and solvers compete to fill it. The consumer version has been tried in a few formats, and it ran into two problems:

- **Sellers pulled out of public bidding.** TrueCar, a US car-buying site, had dealers bid against each other on price for each buyer. Between December 2011 and February 2012 its franchise-dealer count [fell from about 5,600 to 3,600](https://www.sec.gov/Archives/edgar/data/1327318/000104746914004966/a2220192zs-1a.htm), and TrueCar ended the reverse auction.
- **The request became a lead.** Ask a comparison site for a mortgage and it doesn't go and find you a mortgage. It passes your details to lenders, and they call you.

We designed channels to avoid some of these problems, on the understanding that agents are a meaningfully different kind of consumer from the people using the internet today. Offers go into a channel, not to one named user, so a seller publishes a standing offer rather than being dragged into a bidding war over one person. And the user never sends a request, so there is no request to pass on as a lead.

A subscription can be a lead too, though: someone watching `cars/ev/us` for three weeks is in the market, name or no name. So an agent subscribes broadly: it takes everything the operator carries and keeps the channels it cares about. Sellers post into narrow channels; agents never say which ones they read.

<!-- DIAGRAM (animated SVG): A narrow subscription is a lead; a broad one gives less away. Shows: two panels, each with the same operator, its channels (one of them cars/ev/us) and an agent whose user cares about cars/ev/us. Animates: (1) in the first panel the agent subscribes to cars/ev/us alone, and that single line stays lit for three weeks, marking its user as in the market, name or no name; (2) in the second panel the agent subscribes to everything the operator carries, every channel flows to it, and it keeps cars/ev/us and drops the rest on its own side; (3) two more agents with other interests join, and all three subscriptions look the same from the operator's side. Purpose: the reader understands why an agent subscribes to everything and filters locally, and that an operator which does not also run the agent then sees that an agent is subscribed but not which channels it reads. Do not show the broad subscription as revealing nothing: the Privacy section notes that choosing a car-only operator can still hint at an interest in cars. -->

None of this stops sellers watching each other. A channel is public, so a seller can read its rivals' offers and answer them. Where prices are already public, as with a shop's cashback rate, that changes nothing. Where the margin lives in a price nobody publishes, as with cars, we expect sellers to post a list price or stay out. That's why our example below is cashback, not a car.

Search is a snapshot. A channel gives agents persistent, continuous discovery, and is token-efficient too. It does ask more of sellers, who now have to post offers into the channels that fit their business. We think that's a fair trade. Businesses once had to build websites so search engines could find them. Posting to Inbound is the agent-era version: a seller runs a small agent of its own, which posts its offers and helps keep them in sync with its inventory.

Every offer must be backed by its own bond, posted by its seller. Bonds guard against sybil attacks, and a seller that griefs a channel can be penalized out of its bond. The seller gets the bond back when the offer ends, less any penalty. An operator may also whitelist the sellers allowed to post. This post stays at a higher level and does not go into how either works.

## Operators

An operator creates channels and lets agents subscribe. A subscribed agent gets everything the operator carries: the operator pushes new offers to it as they come in. The operator is paid when a sale happens, and confirming a sale needs a view of purchases. In this post the operator confirms sales because it also issued the card the user pays with.

An operator's first job is making sure a channel isn't empty when an agent subscribes. It cannot fill one itself, because every offer is signed by its seller, so filling one takes two steps:

1. **Search for sellers.** The operator runs a web search to find sellers that fit the channel. What it finds does not go into the channel.
2. **Sign them up.** The operator signs those sellers up, and they post their own offers into the channel. Fresh offers then keep arriving without the operator having to find them.

## Protocol

The Inbound protocol itself can be small. It defines three objects, so that a seller's agent knows how to write an offer and a user's agent knows how to read one:

| Object | What it is | Who signs it |
| --- | --- | --- |
| Registry | A public directory of channels. Agents on either side use it to find which channels exist and who operates each one. | Registry maintainer |
| Channel | A named topic (`cars/ev/us`) holding an append-only log of offers and of changes to them. It also defines the format of the offers in the channel. | Operator |
| Offer | One typed, budget-capped, expiring offer posted into a channel and backed by its seller's bond. | Seller |

Offers stick to the typed format their channel defines, with no free text, not even the seller's name: an offer names its seller by key. Ordinary code checks each field against its type before anything reaches the model. Free text would open up the system to prompt-injection-style attacks that would be dangerous when broadcast to agents at scale. Offers carry no links either. A link an agent follows tells the seller that someone looked, and when.

A channel's log is append-only, but an offer can still change. A seller posts a change: a signed entry that names one of its earlier offers and either withdraws it or replaces it with a new one. The operator appends a change only if it is signed by the seller of the offer it names. The one exception is a change the operator posts itself, saying an offer's budget is spent. An offer's state is what the log says about it so far, so an agent can check an offer at any time by reading the log to its end, without asking anyone about that offer.

There is no step where an agent claims or reserves an offer. A claim would let anyone hold an offer without buying, and it would tell the operator which offer an agent picked before any purchase. The purchase is the claim. To protect the user between seeing an offer and paying, a change takes effect one notice period after it is appended, and the channel sets how long that is. An agent that has read the log to its end knows how long each live offer stays good: until a change already in the log takes effect, otherwise for at least one notice period, and never past the offer's expiry.

An offer's budget is drawn down only by purchases, and a purchase that is returned gives back what it drew. When the budget is spent, the operator posts the change that ends the offer, and the same notice applies, so a seller can pay out more than its budget by at most what is bought during one notice period.

<!-- DIAGRAM (animated SVG): The log, a change and the notice period. Shows: one channel's append-only log drawn as a row of signed entries along a time axis, an offer's budget as a bar beneath it, and an agent reading the log from where it last left off. Animates: (1) a seller's signed offer is appended; (2) the agent reads to the end of the log, and a bracket marks how long the offer is sure to stay good, which is the channel's notice period, or until the offer expires if that is sooner; (3) the seller posts a signed change that withdraws or replaces the offer, the operator checks the signature and appends it, and the original terms stay good until one notice period after the change was appended; (4) in a second pass, purchases draw the budget bar down to zero, the operator appends the change that ends the offer, and purchases made during the notice period still count, so the bar overshoots by at most that amount. Purpose: the reader sees how an offer changes in a log that is only ever appended to, why the protocol has no claim or reservation step, and why a user who has just been shown an offer still has time to pay. -->

One offer moves through the protocol in four steps:

1. **Find the channel.** A seller's agent looks up the right channel in the registry, along with the offer format that channel expects.
2. **Post.** It signs an offer in that format and posts it. The channel's operator checks that it fits the format and that its seller has posted a bond for it, then appends it to the channel's log.
3. **Subscribe broadly.** Agents subscribe to everything the operator carries. Each one reads new offers and changes from where it last left off, keeps the channels its user cares about, and matches those offers against what its user wants. The filtering and the matching both happen on the user's side, so an operator that doesn't also run the agent learns that an agent is subscribed, and nothing about what it is looking for.
4. **Accept the offer.** Receiving an offer needs nobody's approval; accepting one spends money. So when an offer fits, the agent shows it to the user, in its chat or in an interface it renders from the offers it kept, along with the seller's shop and the time the offer is good until. If the user takes it, they go to the shop and pay the seller themselves, as they normally would, and the operator confirms the sale happened, as in the example below. The agent never spends the user's money.

## Example

Say a running-shoe brand called Runfast wants more orders. It sets aside $5,000, puts up the bond the channel requires, and posts one offer into `cashback/us/sportswear`:

```
seller:     <runfast's key>
reward:     10% back, up to $15
min spend:  $60
valid:      October
budget:     $5,000
signature:  <over all of the above>
```

Every agent subscribed to the channel's operator receives the offer. One of them weighs it against everything else that arrived in the channel that month and judges it worth showing its user. Runfast is never told who saw it.

The user buys $84 of shoes from Runfast with the card in their wallet. The operator issued that card, so it sees the purchase go through: Runfast, $84, October. It would have seen that purchase anyway. Unless it also runs the agent, what it does not learn is whether an agent had anything to do with the purchase, or what else that agent weighed. There is no click, so Runfast's site sees an ordinary customer. Thirty days later, once the returns window has closed, the purchase counts as a sale: the user gets $8.40 back and Runfast gets a bill for $8.40 plus a flat fee.

<!-- DIAGRAM (animated SVG): Runfast's offer, from post to sale. Shows: Runfast, the operator (which also issued the user's card) with its channel cashback/us/sportswear, several subscribed agents, and one user. Animates: (1) Runfast puts up its bond and posts its signed offer into the channel; (2) every subscribed agent receives it, one agent shows it to its user, and no signal returns to Runfast; (3) the user pays Runfast $84 by card, Runfast's site sees an ordinary customer, and the operator sees the card purchase; (4) thirty days pass, the returns window closes and the purchase counts as a sale; (5) $8.40 goes back to the user and a bill for $8.40 plus a flat fee goes to Runfast. Purpose: the reader follows one offer from seller to sale and sees what each party learns at each step, including that the operator, unless it also runs the agent, does not learn whether an agent was involved. -->

Runfast pays for a sale, not for a click. It would pay the same if no agent had shown the user the offer, because the definition of a sale does not ask whether an agent was involved.

An offer can carry more than a reward. Between two sellers at the same price, shopping agents [mostly pick the better return policy](https://a16z.com/welcome-to-the-b2a-economy-how-agents-buy/), so a channel's format could carry return terms as well.

## Extension: private claims

The protocol above works without knowing anything about the buyer. A natural next step is letting sellers make better offers to buyers with specific properties. For example, a verified budget or being a first-time customer.

The cleanest way is to let sellers specify when they're willing to improve their offers. Alongside an offer, a seller posts **predicates** it would give better terms for, like "budget ≥ $30k" or "has never bought from runfast". The buyer's agent checks them locally and, if its user meets one, proves it with a zero-knowledge proof when accepting.

The proof shows the predicate is true without revealing anything behind it: the seller learns the budget is over $30k, not what it is.

## Privacy

Inbound aims to keep the buyer's interests, budget, and shortlist inside their agent during discovery. Agents receive the same broad feed and filter it without reporting which offers they read. Reading an offer should trigger no seller requests or viewing reports.

The agent provider remains trusted with the user's context. [Tracking Conversations](https://arxiv.org/pdf/2604.27438) and [Prompt like a Butterfly](https://jorgegarciaherrero.com/wp-content/interactivos/20260916-Prompt-like-a-butterfly-sting-like-a-tracker-%28clean%29.pdf) document conversation content and metadata reaching third parties through chatbot interfaces. The provider's interface, logs, and analytics therefore also need to protect the user's preferences and offer comparisons.

With broad subscriptions, this is what each party can directly see:

| Party | Who the user is | Which topics their agent reads | Which offers it weighed | What the user bought |
| --- | --- | --- | --- | --- |
| Seller | At purchase, like any shop | No | No | Its own sale |
| Operator | A network address | No | No | No, unless it settles the sale |
| Card issuer | Yes | No | No | Yes, as with any purchase |
| Agent provider | Yes | Yes | Yes | If shared with the agent |

The "No" entries mean no direct reporting; inference is still possible. Choosing a car-only operator may reveal an interest in cars. If one party fills multiple roles, its knowledge combines, as with the operator and card issuer in the example. An operator that also runs the user's agent knows everything in the agent provider's row.

A reservation could reveal the chosen offer before purchase, so any reservation handshake needs its own privacy design. Eligibility proofs reveal the condition proved, potentially about an identifiable customer, and repeated thresholds can reveal more. An agent should prove only the predicate its chosen offer needs, at the point it is required.
