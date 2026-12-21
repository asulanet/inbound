use crate::Offer;
use commonware_runtime::buffer::paged::CacheRef;
use commonware_storage::journal::contiguous::{
    Contiguous,
    variable::{Config, Journal},
};
use commonware_utils::{NZU16, NZU64, NZUsize};
use futures::channel::mpsc;
use std::ops::Range;

const MAX_STREAMS: usize = 128;
const QUEUED_OFFERS: usize = 64;

/// An offer and where it sits in the channel's log.
pub type Delivery = (u64, Offer);

/// The next position an agent expects in one channel. A replay can overlap, never skip.
#[derive(Default)]
pub struct Cursor(u64);

impl Cursor {
    pub fn position(&self) -> u64 {
        self.0
    }

    /// A repeated entry is harmless. On a gap keep the cursor where it is for recovery.
    pub fn advance(&mut self, position: u64) -> Result<bool, crate::Error> {
        if position < self.0 {
            return Ok(false);
        }
        if position > self.0 {
            return Err(crate::Error::Rejected("missing position"));
        }
        self.0 = position
            .checked_add(1)
            .ok_or(crate::Error::Rejected("cursor overflow"))?;
        Ok(true)
    }
}

/// What a subscriber holds. In a deployment this is the far end of an SSE stream; the direction
/// is what matters — the operator writes to it, the agent never asks.
pub struct Subscription(mpsc::Receiver<Delivery>);

impl Subscription {
    pub async fn next(&mut self) -> Option<Delivery> {
        use futures::StreamExt;
        self.0.next().await
    }
}

/// One channel: an append-only log of offers, and everyone waiting to be told about them.
pub struct Channel<E: commonware_storage::Context> {
    name: String,
    journal: Option<Journal<E, Offer>>,
    subscribers: Vec<mpsc::Sender<Delivery>>,
}

impl<E: commonware_storage::Context> Channel<E> {
    pub async fn open(context: E, name: &str) -> Result<Self, crate::Error> {
        let page_cache = CacheRef::from_pooler(&context, NZU16!(4096), NZUsize!(64));
        let journal = Journal::init(
            context,
            Config {
                partition: format!("inbound_{}", name.replace('/', "_")),
                items_per_section: NZU64!(1024),
                compression: None,
                codec_config: (),
                page_cache,
                write_buffer: NZUsize!(65536),
                replay_buffer: NZUsize!(262144),
            },
        )
        .await?;
        Ok(Self {
            name: name.to_string(),
            journal: Some(journal),
            subscribers: Vec::new(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn subscribers(&self) -> usize {
        self.subscribers
            .iter()
            .filter(|sender| !sender.is_closed())
            .count()
    }

    /// An agent asks to be told. The operator records a queue and nothing else: not who the agent
    /// is, not who it acts for, not what it is looking for.
    pub fn subscribe(&mut self) -> Subscription {
        self.subscribers.retain(|sender| !sender.is_closed());
        // One slot belongs to the sender. A lagging reader gets a contiguous prefix and
        // then a closed stream, so it can resume from the journal at its own speed.
        let (sender, receiver) = mpsc::channel(QUEUED_OFFERS - 1);
        self.subscribers.push(sender);
        Subscription(receiver)
    }

    /// Take the replay boundary and register for subsequent posts in one borrow.
    /// The journal owns the positions before the boundary, the queue owns the rest.
    pub fn subscribe_from(
        &mut self,
        since: Option<u64>,
    ) -> Result<(Range<u64>, Subscription), crate::Error> {
        let bounds = self.journal.as_ref().ok_or(crate::Error::Closed)?.bounds();
        let start = since.unwrap_or(bounds.end);
        if start < bounds.start || start > bounds.end {
            return Err(crate::Error::Rejected("position outside channel"));
        }
        if self.subscribers() >= MAX_STREAMS {
            return Err(crate::Error::Full);
        }
        Ok((start..bounds.end, self.subscribe()))
    }

    /// A seller posts. Bad signatures and offers meant for another channel are refused; the rest
    /// are appended and pushed to everyone listening. Subscribers that went away are dropped.
    pub async fn post(&mut self, offer: &Offer) -> Result<u64, crate::Error> {
        if !offer.verify() {
            return Err(crate::Error::Rejected("signature"));
        }
        if offer.body.channel != self.name {
            return Err(crate::Error::Rejected("wrong channel"));
        }
        let journal = self.journal.take().ok_or(crate::Error::Closed)?;
        let (journal, position) = journal.append(offer).await?;
        self.journal = Some(journal.commit().await?);

        self.subscribers
            .retain_mut(|sender| sender.try_send((position, offer.clone())).is_ok());
        Ok(position)
    }

    pub fn tip(&self) -> u64 {
        self.journal.as_ref().map(Journal::size).unwrap_or(0)
    }

    /// Catch-up for an agent that was not connected when something was pushed.
    pub async fn since(&self, cursor: u64) -> Result<Vec<Delivery>, crate::Error> {
        self.page(cursor, u64::MAX).await
    }

    /// Release the channel between pages so a long replay does not hold up sellers.
    pub async fn page(&self, cursor: u64, limit: u64) -> Result<Vec<Delivery>, crate::Error> {
        let journal = self.journal.as_ref().ok_or(crate::Error::Closed)?;
        let bounds = journal.bounds();
        let start = cursor.max(bounds.start);
        let end = start.saturating_add(limit).min(bounds.end);
        let mut out = Vec::new();
        for position in start..end {
            out.push((position, journal.read(position).await?));
        }
        Ok(out)
    }
}
