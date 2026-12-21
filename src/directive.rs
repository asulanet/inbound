//! What a person told their agent to watch for.
//!
//! A directive is the standing instruction: the topics to listen on, what the person would
//! actually spend, and how good something has to be before it is worth interrupting them. It is
//! the agent's whole brief, and none of it is ever sent to a channel or a seller.

use crate::{Buyer, Offer, rank};
use commonware_cryptography::sha256::Digest;

#[derive(Clone, Debug)]
pub struct Directive {
    /// What the person would say they are after, in their own words. For display only; no part of
    /// the protocol reads it.
    pub about: String,
    /// The topics to subscribe to.
    pub channels: Vec<String>,
    /// What they would actually spend, in cents. Rewards are judged against this, so a $4 coffee
    /// and a $30,000 car are not compared on percentages.
    pub budget: u64,
    /// Do not interrupt for less than this, in cents.
    pub worth_waking_me: u64,
    /// Stop watching at this Unix timestamp, in seconds.
    pub until: u64,
}

/// What the agent decided after an arrival or expiry.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nothing has changed for this person, or nothing is left.
    Ignore,
    /// Worth holding, but not worth a notification on its own.
    Hold { seller: String, worth: u64 },
    /// Good enough that the person asked to hear about it.
    Surface { seller: String, worth: u64 },
}

struct Holding {
    id: Digest,
    worth: u64,
    expires: u64,
    announced: bool,
}

/// One person's agent: the facts it knows about them, and the brief they gave it.
pub struct Agent {
    pub buyer: Buyer,
    pub directive: Directive,
    held: Option<Holding>,
    pub ignored: u32,
}

impl Agent {
    pub fn new(buyer: Buyer, directive: Directive) -> Self {
        Self {
            buyer,
            directive,
            held: None,
            ignored: 0,
        }
    }

    /// Value of the best live offer at the last review.
    pub fn best_so_far(&self) -> Option<u64> {
        self.held.as_ref().map(|held| held.worth)
    }

    /// Only the current winner's expiry can change the answer on a quiet channel.
    pub fn next_review(&self) -> u64 {
        let until = self.directive.until;
        self.held
            .as_ref()
            .map_or(until, |held| held.expires.min(until))
    }

    /// Reconsider the whole set. When the winner expires, a smaller reward can win.
    pub fn consider(&mut self, seen: &[Offer], now: u64) -> Decision {
        if now >= self.directive.until {
            self.held = None;
            return Decision::Ignore;
        }
        let mut buyer = self.buyer.clone();
        buyer.basket = self.directive.budget;

        let Some(top) = rank(seen, &buyer, now)
            .into_iter()
            .find(|entry| self.directive.channels.contains(&entry.offer.body.channel))
        else {
            self.held = None;
            self.ignored = self.ignored.saturating_add(1);
            return Decision::Ignore;
        };

        let id = top.offer.id();
        let announce = top.worth >= self.directive.worth_waking_me;
        let previous = self.held.replace(Holding {
            id,
            worth: top.worth,
            expires: top.offer.body.expires,
            announced: announce,
        });
        if previous.is_some_and(|old| old.id == id && old.announced == announce) {
            self.ignored = self.ignored.saturating_add(1);
            return Decision::Ignore;
        }

        let seller = crate::name_of(&top.offer.body.seller);
        if announce {
            return Decision::Surface {
                seller,
                worth: top.worth,
            };
        }
        Decision::Hold {
            seller,
            worth: top.worth,
        }
    }
}

/// The two people in the demo. Same channels are available to both; they ask for different things
/// and know different things, so they end up somewhere different.
pub fn directive_for(who: &str) -> Directive {
    match who {
        "sam" => Directive {
            about: "coffee, and shoes if something is unusually good".into(),
            channels: vec!["cashback/us/coffee".into(), "cashback/us/sportswear".into()],
            budget: 5_000,
            worth_waking_me: 800,
            until: u64::MAX,
        },
        _ => Directive {
            about: "running shoes before the marathon".into(),
            channels: vec!["cashback/us/sportswear".into()],
            budget: 12_000,
            worth_waking_me: 2_500,
            until: u64::MAX,
        },
    }
}
