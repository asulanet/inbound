//! An agent acting on a directive.
//!
//! It reads the registry to find the channels its directive names, subscribes to each, verifies
//! every offer from the bytes the seller signed, and interrupts its person only when something
//! clears the bar they set.

use commonware_codec::DecodeExt;
use commonware_cryptography::Signer;
use commonware_cryptography::ed25519::PrivateKey;
use commonware_runtime::{Clock, Runner, tokio as cw};
use commonware_utils::SystemTimeExt;
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use inbound::{Agent, Buyer, Cursor, Decision, Offer, directive_for};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, UNIX_EPOCH};

const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const GREEN: &str = "\x1b[32m";
const RESET: &str = "\x1b[0m";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    cw::Runner::default().start(run)
}

async fn run(clock: cw::Context) -> Result<(), Box<dyn std::error::Error>> {
    let base = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "http://127.0.0.1:7402".into());
    let who = std::env::args().nth(2).unwrap_or_else(|| "maya".into());
    let mut agent = Agent::new(buyer(&who), directive_for(&who));

    println!("\n{BOLD}{who}{RESET}{DIM} told their agent:{RESET}");
    println!("  {DIM}watching for{RESET} {}", agent.directive.about);
    println!(
        "  {DIM}would spend{RESET} ${}   {DIM}wake me at{RESET} ${:.2}",
        agent.directive.budget / 100,
        agent.directive.worth_waking_me as f64 / 100.0
    );

    // Find the channels the directive names, and how to reach each one.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(45))
        .build()?;
    let registry: Value = fetch_json(client.get(format!("{base}/registry"))).await?;
    let listed = registry
        .get("channels")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut wanted = Vec::new();
    for entry in &listed {
        let Some(name) = entry.get("channel").and_then(Value::as_str) else {
            continue;
        };
        if agent.directive.channels.iter().any(|want| want == name) {
            let stream = entry.get("stream").and_then(Value::as_str).unwrap_or("");
            let since = entry.get("since").and_then(Value::as_str).unwrap_or("");
            let tip = entry.get("offers").and_then(Value::as_u64).unwrap_or(0);
            wanted.push((name.to_string(), stream.to_string(), since.to_string(), tip));
        }
    }
    println!(
        "{DIM}  registry lists {} channels, {} of them wanted{RESET}\n",
        listed.len(),
        wanted.len()
    );

    // Catch up on each, then hold every stream open at once.
    let mut seen: Vec<Offer> = Vec::new();
    let mut streams: Vec<BoxStream<'static, Offer>> = Vec::new();
    for (name, stream_url, since_url, tip) in wanted {
        let mut cursor = Cursor::default();
        let before = seen.len();
        let mut url = reqwest::Url::parse(&since_url)?;
        // Finish the registry snapshot before giving the agent its first choice.
        loop {
            let start = cursor.position();
            url.query_pairs_mut()
                .clear()
                .append_pair("since", &start.to_string());
            let history: Vec<Value> = fetch_json(client.get(url.clone())).await?;
            for entry in history {
                if let Some(offer) = read_offer(&entry, &name, &mut cursor)? {
                    seen.push(offer);
                }
            }
            if cursor.position() >= tip {
                break;
            }
            if cursor.position() == start {
                return Err(
                    format!("{name} stopped at {start} before the advertised tip {tip}").into(),
                );
            }
        }
        println!(
            "  {DIM}subscribed to {name}, caught up on {} offer(s){RESET}",
            seen.len() - before
        );
        streams.push(Box::pin(offers_from(
            client.clone(),
            stream_url,
            name,
            cursor,
        )));
    }
    println!();

    let mut merged = stream::select_all(streams);
    loop {
        let now = clock.current().epoch().as_secs();
        seen.retain(|offer| offer.live_at(now));
        report(&mut agent, &seen, now);
        if now >= agent.directive.until {
            break;
        }

        // An open-ended directive with no winner can wait for the next delivery.
        let review = async {
            match UNIX_EPOCH.checked_add(Duration::from_secs(agent.next_review())) {
                Some(deadline) => clock.sleep_until(deadline).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = review => {}
            delivery = merged.next() => match delivery {
                Some(offer) => seen.push(offer),
                None => break,
            }
        }
    }
    Ok(())
}

const MAX_EVENT_BYTES: usize = 16 * 1024;

/// Bound the registry and catch-up responses even if a relay omits Content-Length.
async fn fetch_json<T: DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, Box<dyn std::error::Error>> {
    let mut response = request.send().await?.error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > 128 * MAX_EVENT_BYTES {
            return Err("oversized channel response".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&body)?)
}

/// Each channel resumes independently. A broken stream leaves its peers running.
fn offers_from(
    client: reqwest::Client,
    url: String,
    name: String,
    mut cursor: Cursor,
) -> impl futures::Stream<Item = Offer> {
    async_stream::stream! {
        let mut delay = 1;
        loop {
            let start = cursor.position();
            let response = client.get(&url).query(&[("since", start)]).send().await;
            if let Ok(response) = response.and_then(reqwest::Response::error_for_status) {
                let mut events = std::pin::pin!(frames(response));
                while let Some(event) = events.next().await {
                    match read_offer(&event, &name, &mut cursor) {
                        Ok(Some(offer)) => yield offer,
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            }
            if cursor.position() > start {
                delay = 1;
            }
            eprintln!("  {name} disconnected, resuming at {} in {delay}s", cursor.position());
            tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
            delay = (delay * 2).min(30);
        }
    }
}

/// A TCP read can contain part of a frame or several. Only consume complete events.
fn frames(response: reqwest::Response) -> impl futures::Stream<Item = Value> {
    async_stream::stream! {
        let mut bytes = response.bytes_stream();
        let mut frame = Vec::new();
        while let Some(Ok(chunk)) = bytes.next().await {
            for &byte in &chunk {
                if frame.len() == MAX_EVENT_BYTES { return; }
                frame.push(byte);
                if !frame.ends_with(b"\n\n") && !frame.ends_with(b"\r\n\r\n") {
                    continue;
                }
                let Ok(text) = std::str::from_utf8(&frame) else { return };
                let data = text.lines()
                    .filter_map(|line| line.strip_prefix("data:"))
                    .collect::<Vec<_>>()
                    .join("\n");
                frame.clear();
                if !data.is_empty() {
                    let Ok(event) = serde_json::from_str(&data) else { return };
                    yield event;
                }
            }
        }
    }
}

/// The position belongs to the log. Only a verified offer in this channel reaches ranking.
fn read_offer(
    value: &Value,
    channel: &str,
    cursor: &mut Cursor,
) -> Result<Option<Offer>, inbound::Error> {
    let position = value["position"]
        .as_u64()
        .ok_or(inbound::Error::Rejected("missing position"))?;
    if !cursor.advance(position)? {
        return Ok(None);
    }
    let offer = value["bytes"]
        .as_str()
        .and_then(|s| hex::decode(s).ok())
        .and_then(|bytes| Offer::decode(bytes.as_slice()).ok())
        .filter(|offer| offer.body.channel == channel && offer.verify());
    Ok(offer)
}

fn report(agent: &mut Agent, seen: &[Offer], now: u64) {
    match agent.consider(seen, now) {
        Decision::Surface { seller, worth } => println!(
            "  {BOLD}worth telling them{RESET} → {seller} at {GREEN}${:.2}{RESET} {DIM}(their bar is ${:.2}){RESET}",
            worth as f64 / 100.0,
            agent.directive.worth_waking_me as f64 / 100.0
        ),
        Decision::Hold { seller, worth } => println!(
            "  {DIM}holding {seller} at ${:.2}, not worth interrupting for{RESET}",
            worth as f64 / 100.0
        ),
        Decision::Ignore => {}
    }
}

fn buyer(who: &str) -> Buyer {
    let runfast = PrivateKey::from_seed(10).public_key();
    match who {
        "sam" => Buyer {
            name: "sam".into(),
            basket: 5_000,
            balance: 40_000,
            spent_with: HashMap::from([(runfast, 22_000)]),
        },
        _ => Buyer {
            name: "maya".into(),
            basket: 12_000,
            balance: 250_000,
            spent_with: HashMap::new(),
        },
    }
}
