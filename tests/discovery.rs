use commonware_runtime::{Runner, deterministic};
use inbound::{Body, Buyer, Channel, Offer, Predicate, Reward, Terms, rank, sellers};
use std::collections::HashMap;

#[test]
fn one_channel_two_buyers() -> Result<(), inbound::Error> {
    deterministic::Runner::seeded(23).start(|context| async move {
        let shops = sellers();
        let runfast = &shops[0];
        let other = &shops[1];
        let mut channel = Channel::open(context, runfast.channel).await?;
        let reward = |basis_points, cap| Reward { basis_points, cap };
        let offer = Offer::sign(
            &runfast.key,
            Body {
                seller: runfast.public_key(),
                channel: runfast.channel.into(),
                reward: reward(1_000, 1_500),
                better: vec![Terms {
                    predicate: Predicate::NeverBoughtFrom(runfast.public_key()),
                    reward: reward(1_500, 1_000),
                }],
                min_spend: 6_000,
                expires: 60,
                nonce: 1,
            },
        );
        let alternative = Offer::sign(
            &other.key,
            Body {
                seller: other.public_key(),
                reward: reward(1_100, 1_500),
                better: vec![],
                expires: 120,
                ..offer.body.clone()
            },
        );
        let mut altered = offer.clone();
        altered.body.reward.basis_points += 1;
        assert!(matches!(
            channel.post(&altered).await,
            Err(inbound::Error::Rejected(_))
        ));
        channel.post(&offer).await?;
        channel.post(&alternative).await?;
        let mut offers: Vec<_> = channel
            .since(0)
            .await?
            .into_iter()
            .map(|(_, item)| item)
            .collect();
        offers.push(altered);

        let mut maya = Buyer {
            name: "maya".into(),
            basket: 8_400,
            balance: 25_000,
            spent_with: HashMap::new(),
        };
        let sam = Buyer {
            name: "sam".into(),
            spent_with: HashMap::from([(runfast.public_key(), 8_400)]),
            ..maya.clone()
        };

        let payouts = |buyer: &Buyer, now| {
            rank(&offers, buyer, now)
                .into_iter()
                .map(|entry| (entry.offer.id(), entry.worth))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            payouts(&maya, 0),
            [(offer.id(), 1_000), (alternative.id(), 924)]
        );
        assert_eq!(
            payouts(&sam, 0),
            [(alternative.id(), 924), (offer.id(), 840)]
        );
        maya.basket = 16_800;
        let large_order = payouts(&maya, 0);
        assert_eq!(large_order.len(), 2);
        assert!(large_order.contains(&(offer.id(), 1_500)));
        assert_eq!(payouts(&maya, 60), [(alternative.id(), 1_500)]);
        assert!(payouts(&maya, 120).is_empty());
        maya.basket = 5_999;
        assert!(payouts(&maya, 0).is_empty());
        assert_eq!(reward(10_000, u64::MAX).on(u64::MAX), u64::MAX);
        assert_eq!(reward(999, 500).on(101), 10);
        Ok(())
    })
}
