//! One of every email with realistic sample data, for `server email-preview`
//! (development only): it sends them all through the configured SMTP server (Mailpit
//! locally) so the designs can be reviewed in a real inbox.

use std::io::{self, Write};
use std::time::Duration;

use domain::calendar::display_date;
use domain::owner::OwnerMessageKind;
use domain::{Email, Paisa};
use integrations::{Mailer, OutgoingEmail};
use time::Date;

use super::{EmailContext, ExpiringPass, OfferFacts, SEND_TIMEOUT};

/// Where previews go unless `--to` says otherwise.
pub const DEFAULT_TO: &str = "preview@collabseal.local";

pub const USAGE: &str = "usage: server email-preview [--to <address>]";

/// Parsed `email-preview` arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewArgs {
    pub to: Email,
}

impl PreviewArgs {
    /// Parses `[--to <address>]` (also `--to=<address>`).
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, String> {
        let mut to = None;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) => (flag.to_owned(), Some(value.to_owned())),
                None => (arg, None),
            };
            if flag != "--to" {
                return Err(format!("unknown argument `{flag}`\n{USAGE}"));
            }
            let value = inline
                .or_else(|| args.next())
                .ok_or_else(|| format!("--to needs a value\n{USAGE}"))?;
            to = Some(value);
        }
        let raw = to.unwrap_or_else(|| DEFAULT_TO.to_owned());
        let to = Email::parse(&raw)
            .map_err(|error| format!("invalid --to address `{raw}`: {error}\n{USAGE}"))?;
        Ok(Self { to })
    }
}

/// One rendered sample.
#[derive(Debug, Clone)]
pub struct Sample {
    /// The builder, plus the variant where there are several (`dispute_resolved
    /// (cancelled)`).
    pub kind: &'static str,
    pub email: OutgoingEmail,
}

const BRAND: &str = "Noor Threads";
const CREATOR: &str = "Ayesha Tariq";
const DEAL: &str = "Winter lawn launch reel";
/// A well-formed but unknown token: the links look real and fail safely.
const SAMPLE_TOKEN: &str = "pReV1eW_t0kEn-oNlY_n0T-rEaL_aBcDeFgHiJkLmNo";
const DEAL_ID: &str = "01938a7e-4c2b-7d1e-9f3a-5b6c7d8e9f01";

/// Every email in reading order (sign-up, offers, delivery, payment, wrap-up, owner
/// messages): all 17 builders, with both pass kinds, both dispute outcomes and all
/// three owner-message kinds. `site` is `APP_BASE_URL` without a trailing slash;
/// `today` anchors the sample dates.
pub fn samples(to: &Email, product: &str, site: &str, today: Date) -> Vec<Sample> {
    let brand = EmailContext {
        to,
        name: Some(BRAND),
        product,
        site,
    };
    let creator = EmailContext {
        to,
        name: Some(CREATOR),
        product,
        site,
    };
    let mut out = account_samples(&brand, &creator, site, today);
    out.extend(deal_samples(&brand, &creator, site, today));
    out.extend(owner_samples(&brand, &creator));
    out
}

fn day(today: Date, offset: i64) -> String {
    display_date(today.saturating_add(time::Duration::days(offset)))
}

fn account_samples(
    brand: &EmailContext<'_>,
    creator: &EmailContext<'_>,
    site: &str,
    today: Date,
) -> Vec<Sample> {
    let verify = format!("{site}/verify-email?token={SAMPLE_TOKEN}");
    let reset = format!("{site}/reset-password?token={SAMPLE_TOKEN}");
    let ends_on = day(today, 3);
    vec![
        Sample {
            kind: "verify_email",
            email: super::verify_email(brand, &verify),
        },
        Sample {
            kind: "verify_creator_email",
            email: super::verify_creator_email(creator, &verify),
        },
        Sample {
            kind: "password_reset",
            email: super::password_reset(brand, &reset),
        },
        Sample {
            kind: "pass_expiring (brand)",
            email: super::pass_expiring(
                brand,
                ExpiringPass::Brand,
                &ends_on,
                &format!("{site}/brand/billing"),
            ),
        },
        Sample {
            kind: "pass_expiring (creator)",
            email: super::pass_expiring(
                creator,
                ExpiringPass::Creator,
                &ends_on,
                &format!("{site}/creator/billing"),
            ),
        },
    ]
}

/// The sample deal, from both sides.
struct Deal<'a> {
    brand: &'a EmailContext<'a>,
    creator: &'a EmailContext<'a>,
    /// To the brand the other side is the creator, and the other way round.
    to_brand: OfferFacts<'static>,
    to_creator: OfferFacts<'static>,
    brand_room: String,
    creator_room: String,
    discover: String,
    amount: String,
    today: Date,
}

fn deal_samples(
    brand: &EmailContext<'_>,
    creator: &EmailContext<'_>,
    site: &str,
    today: Date,
) -> Vec<Sample> {
    let deal = Deal {
        brand,
        creator,
        to_brand: OfferFacts {
            title: DEAL,
            counterpart: CREATOR,
        },
        to_creator: OfferFacts {
            title: DEAL,
            counterpart: BRAND,
        },
        brand_room: format!("{site}/brand/deals/{DEAL_ID}"),
        creator_room: format!("{site}/creator/deals/{DEAL_ID}"),
        discover: format!("{site}/brand/discover"),
        amount: Paisa::new(2_500_000).to_string(),
        today,
    };
    let mut out = offer_samples(&deal);
    out.extend(delivery_samples(&deal));
    out
}

fn offer_samples(deal: &Deal<'_>) -> Vec<Sample> {
    let (brand, creator) = (deal.brand, deal.creator);
    vec![
        Sample {
            kind: "offer_received",
            email: super::offer_received(
                creator,
                &deal.to_creator,
                &deal.amount,
                &day(deal.today, 3),
                &deal.creator_room,
            ),
        },
        Sample {
            kind: "offer_accepted",
            email: super::offer_accepted(brand, &deal.to_brand, &deal.brand_room),
        },
        Sample {
            kind: "offer_declined",
            email: super::offer_declined(
                brand,
                &deal.to_brand,
                Some("Fully booked until mid-December. Would love to do the spring collection!"),
                &deal.discover,
            ),
        },
        Sample {
            kind: "offer_expired",
            email: super::offer_expired(brand, &deal.to_brand, &deal.discover),
        },
    ]
}

fn delivery_samples(deal: &Deal<'_>) -> Vec<Sample> {
    let (brand, creator) = (deal.brand, deal.creator);
    let (to_brand, to_creator) = (&deal.to_brand, &deal.to_creator);
    let (brand_room, creator_room) = (deal.brand_room.as_str(), deal.creator_room.as_str());
    let sample = |kind, email| Sample { kind, email };
    vec![
        sample(
            "deliverable_submitted",
            super::deliverable_submitted(
                brand,
                to_brand,
                "https://www.instagram.com/reel/C9xLawnW1nt/",
                brand_room,
            ),
        ),
        sample(
            "revision_requested",
            super::revision_requested(
                creator,
                to_creator,
                "Please show the fabric label up close in the first 3 seconds & tag @noorthreads in the caption.",
                creator_room,
            ),
        ),
        sample(
            "deliverable_approved",
            super::deliverable_approved(
                creator,
                to_creator,
                false,
                &day(deal.today, 7),
                creator_room,
            ),
        ),
        sample(
            "payment_marked",
            super::payment_marked(
                creator,
                to_creator,
                false,
                &deal.amount,
                Some("JazzCash TXN 0123 4567"),
                creator_room,
            ),
        ),
        sample(
            "deal_completed",
            super::deal_completed(creator, to_creator, creator_room),
        ),
        sample(
            "dispute_resolved (completed)",
            super::dispute_resolved(
                creator,
                to_creator,
                true,
                "The reel is live again and Noor Threads confirmed the payment reached you.",
                creator_room,
            ),
        ),
        sample(
            "dispute_resolved (cancelled)",
            super::dispute_resolved(
                brand,
                to_brand,
                false,
                "The reel was never posted, so we closed the deal without a payment.",
                brand_room,
            ),
        ),
        sample(
            "review_received",
            super::review_received(
                creator,
                to_creator,
                5,
                Some(
                    "Ayesha delivered early & the reel did great numbers. Booking her again for spring!",
                ),
                creator_room,
            ),
        ),
        sample(
            "payment_late",
            super::payment_late(
                brand,
                to_brand,
                false,
                &deal.amount,
                &day(deal.today, -3),
                3,
                brand_room,
            ),
        ),
    ]
}

fn owner_samples(brand: &EmailContext<'_>, creator: &EmailContext<'_>) -> Vec<Sample> {
    vec![
        Sample {
            kind: "owner_message (info)",
            email: super::owner_message(
                creator,
                OwnerMessageKind::Info,
                "Campaign applications are open",
                "Hi Ayesha,\n\nBrands can now post campaigns, and you can apply to them from your dashboard.\nYour profile @ayesha.threads already shows your verified stats, so you're all set.\n\nHappy creating!",
            ),
        },
        Sample {
            kind: "owner_message (warning)",
            email: super::owner_message(
                creator,
                OwnerMessageKind::Warning,
                "About replies to offers",
                "Hi Ayesha,\n\nThree offers to you expired this month without a reply.\nBrands wait on your answer, so please accept or decline within 72 hours.\n\nThanks for keeping things quick for everyone.",
            ),
        },
        Sample {
            kind: "owner_message (final warning)",
            email: super::owner_message(
                brand,
                OwnerMessageKind::FinalWarning,
                "Final notice about late payments",
                "Hi Noor Threads team,\n\nTwo creators reported that you paid after the due date, and one payment is 3 days late right now.\nPlease pay on time and mark deals as paid in the deal room.\n\nIf this happens again we may suspend your brand account.",
            ),
        },
    ]
}

/// Sends every sample through `mailer`, waiting `pause` between sends, and returns one
/// result per sample in `samples` order. They go out in reverse: Mailpit lists the
/// newest first, so its inbox then reads in `samples` order.
pub async fn send_all(
    mailer: &dyn Mailer,
    samples: &[Sample],
    pause: Duration,
) -> Vec<Result<(), String>> {
    let mut results = Vec::with_capacity(samples.len());
    for (i, sample) in samples.iter().enumerate().rev() {
        let result =
            match tokio::time::timeout(SEND_TIMEOUT, mailer.send(sample.email.clone())).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Err(format!("timed out after {SEND_TIMEOUT:?}")),
            };
        results.push(result);
        if i > 0 {
            tokio::time::sleep(pause).await;
        }
    }
    results.reverse();
    results
}

/// The table `email-preview` prints: one line per sample, with its subject and whether
/// it was sent.
pub fn write_table(
    out: &mut impl Write,
    samples: &[Sample],
    results: &[Result<(), String>],
    to: &Email,
    via: &str,
) -> io::Result<()> {
    let sent = results.iter().filter(|result| result.is_ok()).count();
    writeln!(out)?;
    writeln!(
        out,
        "Email preview (development only): {sent} of {} sent to {to} via SMTP {via}",
        samples.len()
    )?;
    writeln!(out)?;
    writeln!(out, "  {:>2}  {:<30} {:<7} SUBJECT", "#", "EMAIL", "STATUS")?;
    for (i, (sample, result)) in samples.iter().zip(results).enumerate() {
        let status = if result.is_ok() { "sent" } else { "FAILED" };
        writeln!(
            out,
            "  {:>2}  {:<30} {status:<7} {}",
            i + 1,
            sample.kind,
            sample.email.subject
        )?;
        if let Err(error) = result {
            writeln!(out, "      error: {error}")?;
        }
    }
    writeln!(out)?;
    writeln!(
        out,
        "Newest first in the inbox, so it reads top to bottom in this order."
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use integrations::InMemoryMailer;
    use time::macros::date;

    use super::*;

    const SITE: &str = "http://localhost:3002";

    fn all() -> Vec<Sample> {
        let to = Email::parse(DEFAULT_TO).unwrap();
        samples(&to, "CollabSeal", SITE, date!(2026 - 12 - 03))
    }

    #[test]
    fn every_email_has_a_sample() {
        let samples = all();
        assert_eq!(samples.len(), 21);
        let mut kinds: Vec<_> = samples.iter().map(|sample| sample.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds.len(), samples.len(), "kinds are unique");
    }

    #[test]
    fn samples_render_in_both_languages_and_stay_escaped() {
        for Sample { kind, email } in all() {
            assert_eq!(email.to.as_str(), DEFAULT_TO);
            assert!(!email.subject.is_empty(), "{kind}");
            let html = email.html_body.as_deref().unwrap_or_default();
            assert!(html.len() > 1_000 && html.len() < 60_000, "{kind}");
            assert!(!email.text_body.is_empty(), "{kind}");
            for part in [email.text_body.as_str(), html] {
                assert!(part.contains("Hi "), "{kind}");
                assert!(part.contains("Assalam-o-Alaikum "), "{kind}");
                assert!(!part.contains('\u{2014}'), "{kind}");
            }
            assert!(html.contains(&format!(r#"src="{SITE}/apple-icon.png""#)));
            // The samples carry `&` and `'`: escaped in the HTML, as-is in the text.
            assert!(!html.contains("& "), "{kind}: raw ampersand");
            assert!(!html.contains("you're"), "{kind}: raw apostrophe");
        }
    }

    #[test]
    fn samples_use_the_sample_data() {
        let samples = all();
        let find = |kind| {
            samples
                .iter()
                .find(|sample| sample.kind == kind)
                .map(|sample| &sample.email)
                .unwrap()
        };
        let offer = find("offer_received");
        assert_eq!(
            offer.subject,
            "New offer from Noor Threads: Winter lawn launch reel"
        );
        assert!(offer.text_body.contains("Hi Ayesha Tariq!"));
        assert!(
            offer
                .text_body
                .contains("Offer: Rs 25,000\nReply by: 6 Dec 2026\n")
        );
        let late = find("payment_late");
        assert!(
            late.text_body
                .contains("was due to Ayesha Tariq on 30 Nov 2026 (3 days ago)")
        );
        let review = find("review_received");
        assert!(review.text_body.contains("early & the reel"));
        assert!(
            review
                .html_body
                .as_deref()
                .unwrap()
                .contains("early &amp; the reel")
        );
        let reset = find("password_reset");
        assert!(
            reset
                .text_body
                .contains(&format!("{SITE}/reset-password?token={SAMPLE_TOKEN}"))
        );
    }

    #[tokio::test]
    async fn sends_every_sample_newest_last_in_reverse() {
        let samples = all();
        let mailer = InMemoryMailer::new();
        let results = send_all(&mailer, &samples, Duration::ZERO).await;
        assert_eq!(results.len(), samples.len());
        assert!(results.iter().all(Result::is_ok));
        let sent = mailer.sent();
        assert_eq!(sent.len(), samples.len());
        // The last sample goes out first, so a newest-first inbox reads in order.
        assert_eq!(sent[0].subject, samples[samples.len() - 1].email.subject);
        assert_eq!(sent[sent.len() - 1].subject, samples[0].email.subject);

        let failing = InMemoryMailer::failing();
        let results = send_all(&failing, &samples[..2], Duration::ZERO).await;
        assert!(results.iter().all(Result::is_err));
        let mut table = Vec::new();
        let to = Email::parse(DEFAULT_TO).unwrap();
        write_table(&mut table, &samples[..2], &results, &to, "localhost:1025").unwrap();
        let table = String::from_utf8(table).unwrap();
        assert!(table.contains("0 of 2 sent to preview@collabseal.local"));
        assert!(table.contains("verify_email"));
        assert!(table.contains("FAILED"));
    }

    #[test]
    fn parses_the_recipient() {
        let parse = |args: &[&str]| PreviewArgs::parse(args.iter().map(|&arg| arg.to_owned()));
        assert_eq!(parse(&[]).unwrap().to.as_str(), DEFAULT_TO);
        assert_eq!(
            parse(&["--to", "Owner@Example.com"]).unwrap().to.as_str(),
            "owner@example.com"
        );
        assert_eq!(
            parse(&["--to=me@chai.pk"]).unwrap().to.as_str(),
            "me@chai.pk"
        );
        assert!(parse(&["--to"]).unwrap_err().contains("needs a value"));
        assert!(
            parse(&["--to", "nope"])
                .unwrap_err()
                .contains("invalid --to")
        );
        assert!(parse(&["--email", "a@b.pk"]).unwrap_err().contains(USAGE));
    }
}
