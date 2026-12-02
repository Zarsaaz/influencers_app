//! Transactional email content and delivery.
//!
//! Copy is bilingual (English, then Roman Urdu) in a friendly, casual tone.
//! Every user-supplied value is HTML-escaped before it reaches the HTML part.
//! Emails are sent in the background (`state.background`) so a slow SMTP server
//! never delays the response.

use std::fmt::Write as _;
use std::time::Duration;

use domain::Email;
use domain::owner::OwnerMessageKind;
use integrations::OutgoingEmail;
use tracing::Instrument as _;

use crate::config::Config;
use crate::state::AppState;

/// Upper bound for a single delivery attempt.
const SEND_TIMEOUT: Duration = Duration::from_secs(30);

/// Product name for subjects and sign-offs (the `EMAIL_FROM` display name).
pub fn product_name(config: &Config) -> String {
    config
        .email_from
        .name
        .clone()
        .unwrap_or_else(|| "DealPakki".to_owned())
}

/// Delivers `email` in the background; failures are logged, never surfaced.
/// `kind` names the email in logs (the address itself is never logged).
pub fn send_in_background(state: &AppState, email: OutgoingEmail, kind: &'static str) {
    let mailer = state.mailer.clone();
    state.background.spawn(
        async move {
            match tokio::time::timeout(SEND_TIMEOUT, mailer.send(email)).await {
                Ok(Ok(())) => tracing::info!(email.kind = kind, "email sent"),
                Ok(Err(error)) => {
                    tracing::error!(email.kind = kind, %error, "failed to send email");
                }
                Err(_) => tracing::error!(email.kind = kind, "timed out sending email"),
            }
        }
        .in_current_span(),
    );
}

/// The variable parts of an email.
pub struct EmailContext<'a> {
    pub to: &'a Email,
    /// Brand or creator name for the greeting, if known.
    pub name: Option<&'a str>,
    pub product: &'a str,
    /// Public website URL, shown in the footer.
    pub site: &'a str,
}

/// "Confirm your email": link to `{APP_BASE_URL}/verify-email?token=…` (valid 24h).
pub fn verify_email(ctx: &EmailContext<'_>, link: &str) -> OutgoingEmail {
    let product = ctx.product;
    Layout {
        subject: format!("Confirm your email for {product}"),
        heading_en: "Confirm your email",
        body_en: vec![
            format!("Thanks for signing up for {product}! Confirm your email address so you can send offers to creators and buy Sparks."),
        ],
        button_en: "Confirm email",
        note_en: "This link works for 24 hours. If you didn't create an account, just ignore this email.",
        heading_ur: "Apna email confirm karein",
        body_ur: vec![
            format!("{product} par sign up karne ka shukriya! Apna email confirm kar lein taake aap creators ko offers bhej sakein aur Sparks khareed sakein."),
        ],
        button_ur: "Email confirm karein",
        note_ur: "Yeh link 24 ghante tak chalega. Agar aap ne account nahi banaya, to is email ko ignore kar dein.",
        footer: format!(
            "You got this email because this address was used to sign up at {}.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// "Confirm your email" for a creator who added an address (Instagram sign-in has none).
pub fn verify_creator_email(ctx: &EmailContext<'_>, link: &str) -> OutgoingEmail {
    let product = ctx.product;
    Layout {
        subject: format!("Confirm your email for {product}"),
        heading_en: "Confirm your email",
        body_en: vec![
            format!("You added this email to your {product} creator account. Confirm it so we can tell you about new offers and deal updates."),
        ],
        button_en: "Confirm email",
        note_en: "This link works for 24 hours. If you didn't add this email, just ignore this message.",
        heading_ur: "Apna email confirm karein",
        body_ur: vec![
            format!("Aap ne yeh email apne {product} creator account mein add kiya hai. Isay confirm kar lein taake hum aap ko naye offers aur deals ki updates bhej sakein."),
        ],
        button_ur: "Email confirm karein",
        note_ur: "Yeh link 24 ghante tak chalega. Agar yeh email aap ne add nahi kiya, to is message ko ignore kar dein.",
        footer: format!(
            "You got this email because this address was added to a creator account at {}.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// "Reset your password": link to `{APP_BASE_URL}/reset-password?token=…` (valid 1h).
pub fn password_reset(ctx: &EmailContext<'_>, link: &str) -> OutgoingEmail {
    let product = ctx.product;
    Layout {
        subject: format!("Reset your {product} password"),
        heading_en: "Reset your password",
        body_en: vec![
            "We got a request to reset your password. Use the button below to choose a new one.".to_owned(),
        ],
        button_en: "Choose a new password",
        note_en: "This link works for 1 hour and only once. Didn't ask for this? Ignore this email and your password stays the same.",
        heading_ur: "Apna password reset karein",
        body_ur: vec![
            "Hamein aap ka password reset karne ki request mili hai. Neeche diye gaye button se naya password chun lein.".to_owned(),
        ],
        button_ur: "Naya password chunein",
        note_ur: "Yeh link 1 ghante tak aur sirf ek dafa chalega. Yeh request aap ne nahi ki? Is email ko ignore kar dein, aap ka password wahi rahega.",
        footer: format!(
            "You got this email because a password reset was requested for your account at {}.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// Which pass an expiry reminder is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiringPass {
    Brand,
    Creator,
}

/// "Your pass ends soon" (`pass_reminders`, 3 days before): link to the billing page.
/// `ends_on` is the Asia/Karachi date, e.g. `5 Dec 2026`.
pub fn pass_expiring(
    ctx: &EmailContext<'_>,
    pass: ExpiringPass,
    ends_on: &str,
    link: &str,
) -> OutgoingEmail {
    let (name, keep_en, keep_ur) = match pass {
        ExpiringPass::Brand => (
            "Brand Pass",
            "Renew it to keep the advanced filters and campaigns. Every renewal adds 10 Sparks to your wallet too.",
            "Advanced filters aur campaigns jaari rakhne ke liye isay renew kar lein. Har renewal par aap ke wallet mein 10 Sparks bhi aate hain.",
        ),
        ExpiringPass::Creator => (
            "Creator Pass",
            "Renew it to keep 30 campaign applications a month, the search boost and your analytics.",
            "Mahine ki 30 campaign applications, search boost aur analytics jaari rakhne ke liye isay renew kar lein.",
        ),
    };
    Layout {
        subject: format!("Your {name} ends on {ends_on}"),
        heading_en: "Your pass ends soon",
        body_en: vec![
            format!("Your {name} ends on {ends_on} (Pakistan time)."),
            keep_en.to_owned(),
        ],
        button_en: "Renew pass",
        note_en: "Renew before it ends and the new 30 days start when the current pass ends, so you don't lose a single day.",
        heading_ur: "Aap ka pass jald khatam ho raha hai",
        body_ur: vec![
            format!("Aap ka {name} {ends_on} (Pakistan time) ko khatam ho jaye ga."),
            keep_ur.to_owned(),
        ],
        button_ur: "Pass renew karein",
        note_ur: "Khatam hone se pehle renew karein to naye 30 din mojooda pass ke baad shuru honge, aap ka ek din bhi zaya nahi hoga.",
        footer: format!(
            "You got this email because your account at {} has a {name}.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// What an offer email says about the deal.
pub struct OfferFacts<'a> {
    /// The deal title.
    pub title: &'a str,
    /// The other side: brand name (to creators) or creator name/handle (to brands).
    pub counterpart: &'a str,
}

/// "New offer" to the creator (only sent when their email is verified): link to the
/// deal. `compensation` is a short summary such as `Rs 25,000` or `Barter (product)`;
/// `expires_on` the Asia/Karachi date the offer lapses.
pub fn offer_received(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    compensation: &str,
    expires_on: &str,
    link: &str,
) -> OutgoingEmail {
    let (brand, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("New offer from {brand}: {title}"),
        heading_en: "You have a new offer",
        body_en: vec![
            format!("{brand} sent you an offer: \"{title}\" ({compensation})."),
            format!("Open it to read the brief and accept or decline. The offer stays open until {expires_on} (Pakistan time)."),
        ],
        button_en: "View offer",
        note_en: "If you don't reply in time the offer expires on its own.",
        heading_ur: "Aap ke liye naya offer",
        body_ur: vec![
            format!("{brand} ne aap ko offer bheja hai: \"{title}\" ({compensation})."),
            format!("Brief parhne aur accept ya decline karne ke liye isay kholein. Yeh offer {expires_on} (Pakistan time) tak khula hai."),
        ],
        button_ur: "Offer dekhein",
        note_ur: "Waqt par jawab na diya to offer khud hi expire ho jaye ga.",
        footer: format!(
            "You got this email because your creator account at {} has this verified email.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// "Offer accepted" to the brand: the deal room is open.
pub fn offer_accepted(ctx: &EmailContext<'_>, facts: &OfferFacts<'_>, link: &str) -> OutgoingEmail {
    let (creator, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("{creator} accepted your offer: {title}"),
        heading_en: "Your offer was accepted",
        body_en: vec![
            format!("Good news! {creator} accepted \"{title}\"."),
            "The deal room is open now: share the details in chat and keep track of the deliverables there.".to_owned(),
        ],
        button_en: "Open deal room",
        note_en: "The Spark for this offer stays spent now that it was accepted.",
        heading_ur: "Aap ka offer accept ho gaya",
        body_ur: vec![
            format!("Khushkhabri! {creator} ne \"{title}\" accept kar liya hai."),
            "Deal room ab khul gaya hai: chat mein details share karein aur deliverables wahin track karein.".to_owned(),
        ],
        button_ur: "Deal room kholein",
        note_ur: "Offer accept hone ke baad is ka Spark wapas nahi hota.",
        footer: format!(
            "You got this email because your brand account at {} sent this offer.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// "Offer declined" to the brand: the Spark was refunded. `reason` is the creator's
/// note, if they left one.
pub fn offer_declined(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    reason: Option<&str>,
    link: &str,
) -> OutgoingEmail {
    let (creator, title) = (facts.counterpart, facts.title);
    let mut body_en = vec![format!("{creator} declined \"{title}\".")];
    let mut body_ur = vec![format!("{creator} ne \"{title}\" decline kar diya.")];
    if let Some(reason) = reason {
        body_en.push(format!("Their note: \"{reason}\""));
        body_ur.push(format!("Un ka note: \"{reason}\""));
    }
    body_en.push(
        "We refunded the Spark to your wallet, so you can send an offer to someone else."
            .to_owned(),
    );
    body_ur.push("Spark aap ke wallet mein wapas aa gaya hai, aap kisi aur creator ko offer bhej sakte hain.".to_owned());
    Layout {
        subject: format!("{creator} declined your offer: {title}"),
        heading_en: "Your offer was declined",
        body_en,
        button_en: "Find more creators",
        note_en: "Tip: offers with a clear brief and a fair amount get accepted more often.",
        heading_ur: "Aap ka offer decline ho gaya",
        body_ur,
        button_ur: "Aur creators dhoondein",
        note_ur: "Tip: saaf brief aur munasib raqam wale offers zyada accept hote hain.",
        footer: format!(
            "You got this email because your brand account at {} sent this offer.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// "Offer expired" to the brand (no reply within 72 hours): the Spark was refunded.
pub fn offer_expired(ctx: &EmailContext<'_>, facts: &OfferFacts<'_>, link: &str) -> OutgoingEmail {
    let (creator, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("Your offer to {creator} expired: {title}"),
        heading_en: "Your offer expired",
        body_en: vec![
            format!("{creator} didn't reply to \"{title}\" within 72 hours, so the offer expired."),
            "We refunded the Spark to your wallet. You can send a new offer any time.".to_owned(),
        ],
        button_en: "Find more creators",
        note_en: "Creators reply faster to offers with a clear brief and deadline.",
        heading_ur: "Aap ka offer expire ho gaya",
        body_ur: vec![
            format!("{creator} ne 72 ghante mein \"{title}\" ka jawab nahi diya, is liye offer expire ho gaya."),
            "Spark aap ke wallet mein wapas aa gaya hai. Aap jab chahein naya offer bhej sakte hain.".to_owned(),
        ],
        button_ur: "Aur creators dhoondein",
        note_ur: "Saaf brief aur deadline wale offers ka jawab creators jaldi dete hain.",
        footer: format!(
            "You got this email because your brand account at {} sent this offer.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

fn deal_footer(ctx: &EmailContext<'_>) -> String {
    format!(
        "You got this email because your account at {} is part of this deal.",
        ctx.site
    )
}

/// "Deliverable submitted" to the brand: the creator's post is ready for review.
/// `post_url` is the verified Instagram permalink.
pub fn deliverable_submitted(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    post_url: &str,
    link: &str,
) -> OutgoingEmail {
    let (creator, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("{creator} submitted their post: {title}"),
        heading_en: "A post is ready for review",
        body_en: vec![
            format!("{creator} posted the deliverable for \"{title}\": {post_url}"),
            "We checked that it is live on their Instagram. Approve it, or ask for changes with a short note.".to_owned(),
        ],
        button_en: "Review the post",
        note_en: "Once you approve, the payment due date in the deal applies.",
        heading_ur: "Post review ke liye tayyar hai",
        body_ur: vec![
            format!("{creator} ne \"{title}\" ki post kar di hai: {post_url}"),
            "Hum ne check kar liya hai ke yeh un ke Instagram par live hai. Isay approve karein, ya chhote se note ke saath changes maangein.".to_owned(),
        ],
        button_ur: "Post review karein",
        note_ur: "Approve karne ke baad deal mein di gayi payment ki tareekh laagu hoti hai.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Revision requested" to the creator, with the brand's note.
pub fn revision_requested(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    note: &str,
    link: &str,
) -> OutgoingEmail {
    let (brand, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("{brand} asked for changes: {title}"),
        heading_en: "Changes requested",
        body_en: vec![
            format!("{brand} reviewed your post for \"{title}\" and asked for a few changes:"),
            format!("\"{note}\""),
            "Update the post (or share a new one) and submit the link again from the deal room."
                .to_owned(),
        ],
        button_en: "Open deal room",
        note_en: "Questions? Reply in the deal chat so everything stays in one place.",
        heading_ur: "Changes maangi gayi hain",
        body_ur: vec![
            format!("{brand} ne \"{title}\" ki aap ki post dekhi aur kuch changes maangi hain:"),
            format!("\"{note}\""),
            "Post update karein (ya nayi post karein) aur deal room se link dobara submit karein."
                .to_owned(),
        ],
        button_ur: "Deal room kholein",
        note_ur: "Koi sawal? Deal chat mein poochein taa ke sab kuch ek jagah rahe.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Approved" to the creator: payment (or, for barter, the product) is due by `due`.
pub fn deliverable_approved(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    barter: bool,
    due: &str,
    link: &str,
) -> OutgoingEmail {
    let (brand, title) = (facts.counterpart, facts.title);
    let (owed_en, owed_ur) = if barter {
        ("the product is due", "product")
    } else {
        ("your payment is due", "payment")
    };
    Layout {
        subject: format!("{brand} approved your post: {title}"),
        heading_en: "Your post was approved",
        body_en: vec![
            format!("Great work! {brand} approved your post for \"{title}\"."),
            format!("As agreed, {owed_en} by {due}. We'll let you know when they mark it as sent."),
        ],
        button_en: "View deal",
        note_en: "If it doesn't arrive in time, we remind the brand automatically.",
        heading_ur: "Aap ki post approve ho gayi",
        body_ur: vec![
            format!("Zabardast! {brand} ne \"{title}\" ki aap ki post approve kar di hai."),
            format!("Tay shuda waqt ke mutabiq {owed_ur} {due} tak milni chahiye. Brand jab isay bhejne ka mark kare ga, hum aap ko bata dein ge."),
        ],
        button_ur: "Deal dekhein",
        note_ur: "Agar waqt par na mile to hum brand ko khud yaad dila dete hain.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Payment marked" to the creator: the brand says it paid (or delivered the product,
/// for barter). `summary` is the compensation, e.g. `Rs 25,000`.
pub fn payment_marked(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    barter: bool,
    summary: &str,
    reference: Option<&str>,
    link: &str,
) -> OutgoingEmail {
    let (brand, title) = (facts.counterpart, facts.title);
    let (subject, heading_en, heading_ur, mut body_en, mut body_ur) = if barter {
        (
            format!("{brand} sent your product: {title}"),
            "Your product is on its way",
            "Aap ka product bhej diya gaya",
            vec![format!(
                "{brand} marked the product for \"{title}\" as delivered."
            )],
            vec![format!(
                "{brand} ne \"{title}\" ka product deliver karne ka mark kiya hai."
            )],
        )
    } else {
        (
            format!("{brand} marked your payment as sent: {title}"),
            "Payment marked as sent",
            "Payment bhejne ka mark ho gaya",
            vec![format!(
                "{brand} marked the payment for \"{title}\" ({summary}) as sent."
            )],
            vec![format!(
                "{brand} ne \"{title}\" ki payment ({summary}) bhejne ka mark kiya hai."
            )],
        )
    };
    if let Some(reference) = reference {
        body_en.push(format!("Reference: {reference}"));
        body_ur.push(format!("Reference: {reference}"));
    }
    body_en
        .push("Once it reaches you, confirm it in the deal room to complete the deal.".to_owned());
    body_ur.push(
        "Milne ke baad deal room mein confirm karein taa ke deal mukammal ho jaye.".to_owned(),
    );
    Layout {
        subject,
        heading_en,
        body_en,
        button_en: "Confirm receipt",
        note_en: "Didn't receive it? Tell the brand in the chat first; you can open a dispute from the deal room if needed.",
        heading_ur,
        body_ur,
        button_ur: "Confirm karein",
        note_ur: "Nahi mila? Pehle chat mein brand ko batayein; zaroorat ho to deal room se dispute khol sakte hain.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Deal completed" to each side (`facts.counterpart` is the other side): invites a
/// review.
pub fn deal_completed(ctx: &EmailContext<'_>, facts: &OfferFacts<'_>, link: &str) -> OutgoingEmail {
    let (other, title) = (facts.counterpart, facts.title);
    Layout {
        subject: format!("Deal completed: {title}"),
        heading_en: "Deal completed",
        body_en: vec![
            format!("\"{title}\" with {other} is complete. Thanks for keeping it smooth!"),
            format!("Take a moment to rate {other}. Reviews help everyone on the platform pick good partners."),
        ],
        button_en: "Leave a review",
        note_en: "Reviews are public on profiles and can't be edited later.",
        heading_ur: "Deal mukammal ho gayi",
        body_ur: vec![
            format!("{other} ke saath \"{title}\" mukammal ho gayi hai. Shukriya!"),
            format!("Ek minute nikaal kar {other} ko rate karein. Reviews se sab ko achay partners chunne mein madad milti hai."),
        ],
        button_ur: "Review dein",
        note_ur: "Reviews profiles par sab ko nazar aate hain aur baad mein edit nahi ho sakte.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Dispute resolved" to both parties of a disputed deal an admin closed
/// (`completed`: the deal counts as done; otherwise it was cancelled).
pub fn dispute_resolved(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    completed: bool,
    note: &str,
    link: &str,
) -> OutgoingEmail {
    let (other, title) = (facts.counterpart, facts.title);
    let (outcome_en, outcome_ur, next_en, next_ur) = if completed {
        (
            "closed it as completed",
            "isay mukammal qarar de kar band kar diya hai",
            format!("You can now leave a review for {other}."),
            format!("Ab aap {other} ko review de sakte hain."),
        )
    } else {
        (
            "closed it as cancelled",
            "isay cancel kar ke band kar diya hai",
            "The deal is closed and its chat is read-only.".to_owned(),
            "Deal band ho gayi hai aur us ki chat ab sirf parhi ja sakti hai.".to_owned(),
        )
    };
    Layout {
        subject: format!("Dispute resolved: {title}"),
        heading_en: "Dispute resolved",
        body_en: vec![
            format!("Our team reviewed the dispute on \"{title}\" with {other} and {outcome_en}."),
            format!("Note from our team: {note}"),
            next_en,
        ],
        button_en: "Open the deal",
        note_en: "Questions about this decision? Reply to this email.",
        heading_ur: "Dispute ka faisla ho gaya",
        body_ur: vec![
            format!(
                "Hamari team ne {other} ke saath \"{title}\" ka dispute dekha aur {outcome_ur}."
            ),
            format!("Team ka note: {note}"),
            next_ur,
        ],
        button_ur: "Deal kholein",
        note_ur: "Is faisle ke baare mein sawal hai? Is email ka jawab dein.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "New review" to the reviewee (`facts.counterpart` is the reviewer).
pub fn review_received(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    rating: i16,
    comment: Option<&str>,
    link: &str,
) -> OutgoingEmail {
    let (reviewer, title) = (facts.counterpart, facts.title);
    let mut body_en = vec![format!(
        "{reviewer} rated you {rating} out of 5 for \"{title}\"."
    )];
    let mut body_ur = vec![format!(
        "{reviewer} ne \"{title}\" ke liye aap ko 5 mein se {rating} rating di hai."
    )];
    if let Some(comment) = comment {
        body_en.push(format!("\"{comment}\""));
        body_ur.push(format!("\"{comment}\""));
    }
    Layout {
        subject: format!("{reviewer} left you a review"),
        heading_en: "You got a new review",
        body_en,
        button_en: "View review",
        note_en: "Haven't reviewed them yet? You can do it from the same deal.",
        heading_ur: "Aap ko naya review mila",
        body_ur,
        button_ur: "Review dekhein",
        note_ur: "Abhi tak un ko review nahi diya? Usi deal se de sakte hain.",
        footer: deal_footer(ctx),
    }
    .render(ctx, link)
}

/// "Payment late" to the brand (`payment_reminders`, at most once a day per deal).
pub fn payment_late(
    ctx: &EmailContext<'_>,
    facts: &OfferFacts<'_>,
    barter: bool,
    summary: &str,
    due: &str,
    days_late: i64,
    link: &str,
) -> OutgoingEmail {
    let (creator, title) = (facts.counterpart, facts.title);
    let days_en = if days_late == 1 {
        "1 day".to_owned()
    } else {
        format!("{days_late} days")
    };
    let (subject, first_en, first_ur, action_en, action_ur, button_en, button_ur) = if barter {
        (
            format!("Product overdue: {title}"),
            format!("The product for \"{title}\" was due to {creator} on {due} ({days_en} ago)."),
            format!(
                "\"{title}\" ka product {creator} ko {due} tak milna tha ({days_late} din pehle)."
            ),
            "Please send it and mark it as delivered in the deal room.",
            "Barah-e-karam isay bhej kar deal room mein delivered mark karein.",
            "Mark as delivered",
            "Delivered mark karein",
        )
    } else {
        (
            format!("Payment overdue: {title}"),
            format!(
                "Payment of {summary} for \"{title}\" was due to {creator} on {due} ({days_en} ago)."
            ),
            format!(
                "\"{title}\" ki payment ({summary}) {creator} ko {due} tak milni thi ({days_late} din pehle)."
            ),
            "Please pay and mark the deal as paid in the deal room.",
            "Barah-e-karam payment kar ke deal room mein paid mark karein.",
            "Mark as paid",
            "Paid mark karein",
        )
    };
    Layout {
        subject,
        heading_en: "A deal is overdue",
        body_en: vec![
            first_en,
            action_en.to_owned(),
            "Paying on time keeps your pays-on-time score high, and creators check it before accepting offers.".to_owned(),
        ],
        button_en,
        note_en: "Already sent it? Mark it in the deal room and these reminders stop.",
        heading_ur: "Deal ki adaigi late hai",
        body_ur: vec![
            first_ur,
            action_ur.to_owned(),
            "Waqt par adaigi se aap ka pays-on-time score acha rehta hai, aur creators offer accept karne se pehle isay dekhte hain.".to_owned(),
        ],
        button_ur,
        note_ur: "Pehle hi bhej diya hai? Deal room mein mark kar dein, phir yeh reminders band ho jayen ge.",
        footer: format!(
            "You got this email because your brand account at {} has this deal.",
            ctx.site
        ),
    }
    .render(ctx, link)
}

/// Shared structure: English section, Roman Urdu section, one action link each.
/// A message from the platform owner (owner console): the owner's own subject and
/// plain text, framed with a short bilingual header and footer. The owner's text is
/// shown once (it is in whatever language they wrote it) and escaped like every other
/// value.
pub fn owner_message(
    ctx: &EmailContext<'_>,
    kind: OwnerMessageKind,
    subject: &str,
    body: &str,
) -> OutgoingEmail {
    let product = ctx.product;
    let (note_en, note_ur) = match kind {
        OwnerMessageKind::Info => ("", ""),
        OwnerMessageKind::Warning => (
            "This is a warning about your account. Please read it carefully.",
            "Yeh aap ke account ke baare mein ek warning hai. Baraye meherbani isay ghaur se parhein.",
        ),
        OwnerMessageKind::FinalWarning => (
            "This is a final warning. If nothing changes, we may suspend your account.",
            "Yeh aakhri warning hai. Agar kuch nahi badla to hum aap ka account suspend kar sakte hain.",
        ),
    };
    let intro_en = format!("Here is a message for you from the {product} team.");
    let intro_ur = format!("{product} team ki taraf se aap ke liye ek paigham hai.");
    let footer = format!(
        "You got this email because you have an account at {}. Questions? Reach us through the website.",
        ctx.site
    );
    let greeting = ctx.name.map(|name| format!(" {name}")).unwrap_or_default();

    let join = |intro: &str, note: &str| {
        if note.is_empty() {
            intro.to_owned()
        } else {
            format!("{intro} {note}")
        }
    };
    let (lead_en, lead_ur) = (join(&intro_en, note_en), join(&intro_ur, note_ur));
    let text_body = format!(
        "Hi{greeting}!\n\n{lead_en}\n\nAssalam-o-Alaikum{greeting}!\n\n{lead_ur}\n\n\
         ----------------------------------------\n\n\
         {body}\n\n\
         ----------------------------------------\n\n\
         Cheers,\nTeam {product}\n{site}\n\n--\n{footer}\n",
        site = ctx.site,
    );

    let h = escape_html;
    let p = |text: &str| {
        format!(
            r#"<p style="margin:0 0 16px;font-size:16px;line-height:1.5;color:#1f2937">{text}</p>"#
        )
    };
    // The owner's text: paragraphs on blank lines, line breaks kept.
    let message: String = body
        .split("\n\n")
        .map(|paragraph| {
            let lines: Vec<String> = paragraph.lines().map(h).collect();
            p(&lines.join("<br>"))
        })
        .collect();
    let html_body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title></head>
<body style="margin:0;padding:24px;background:#f5f3ff;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif">
<div style="max-width:560px;margin:0 auto;background:#ffffff;border-radius:16px;padding:32px">
{hello_en}{lead_en}{hello_ur}{lead_ur}
<div style="margin:8px 0 24px;padding:16px 20px;border-left:4px solid #6d28d9;background:#faf5ff;border-radius:8px">
{message}</div>
<p style="margin:24px 0 0;font-size:16px;color:#1f2937">Cheers,<br>Team {product}<br><a href="{site}" style="color:#6d28d9">{site}</a></p>
<p style="margin:24px 0 0;font-size:12px;color:#6b7280">{footer}</p>
</div></body></html>"#,
        title = h(subject),
        hello_en = p(&format!("Hi{}!", h(&greeting))),
        lead_en = p(&h(&lead_en)),
        hello_ur = p(&format!("Assalam-o-Alaikum{}!", h(&greeting))),
        lead_ur = p(&h(&lead_ur)),
        product = h(product),
        site = h(ctx.site),
        footer = h(&footer),
    );
    OutgoingEmail {
        to: ctx.to.clone(),
        subject: subject.to_owned(),
        text_body,
        html_body: Some(html_body),
    }
}

struct Layout {
    subject: String,
    heading_en: &'static str,
    body_en: Vec<String>,
    button_en: &'static str,
    note_en: &'static str,
    heading_ur: &'static str,
    body_ur: Vec<String>,
    button_ur: &'static str,
    note_ur: &'static str,
    footer: String,
}

impl Layout {
    fn render(self, ctx: &EmailContext<'_>, link: &str) -> OutgoingEmail {
        OutgoingEmail {
            to: ctx.to.clone(),
            subject: self.subject.clone(),
            text_body: self.text(ctx, link),
            html_body: Some(self.html(ctx, link)),
        }
    }

    fn greeting(ctx: &EmailContext<'_>) -> String {
        ctx.name.map(|name| format!(" {name}")).unwrap_or_default()
    }

    fn text(&self, ctx: &EmailContext<'_>, link: &str) -> String {
        let greeting = Self::greeting(ctx);
        let (product, site, footer) = (ctx.product, ctx.site, &self.footer);
        let (body_en, body_ur) = (self.body_en.join("\n\n"), self.body_ur.join("\n\n"));
        let (note_en, note_ur) = (self.note_en, self.note_ur);
        format!(
            "Hi{greeting}!\n\n{body_en}\n\n{link}\n\n{note_en}\n\n\
             ----------------------------------------\n\n\
             Assalam-o-Alaikum{greeting}!\n\n{body_ur}\n\n{link}\n\n{note_ur}\n\n\
             Cheers,\nTeam {product}\n{site}\n\n--\n{footer}\n"
        )
    }

    fn html(&self, ctx: &EmailContext<'_>, link: &str) -> String {
        let h = escape_html;
        let p = |body: &str| {
            format!(
                r#"<p style="margin:0 0 16px;font-size:16px;line-height:1.5;color:#1f2937">{body}</p>"#
            )
        };
        let button = |label: &str| {
            format!(
                r#"<p style="margin:0 0 16px"><a href="{href}" style="display:inline-block;background:#6d28d9;color:#ffffff;text-decoration:none;font-weight:600;padding:12px 20px;border-radius:10px">{label}</a></p>"#,
                href = h(link),
                label = h(label),
            )
        };
        let small = |body: &str| {
            format!(
                r#"<p style="margin:0 0 16px;font-size:14px;line-height:1.5;color:#6b7280">{body}</p>"#
            )
        };
        let greeting = h(&Self::greeting(ctx));
        let (product, site) = (h(ctx.product), h(ctx.site));
        let section = |hello: &str, body: &[String], label: &str, note: &str| {
            let mut out = p(&format!("{hello}{greeting}!"));
            for paragraph in body {
                out.push_str(&p(&h(paragraph)));
            }
            out.push_str(&button(label));
            out.push_str(&small(&h(note)));
            out
        };
        let mut html = String::new();
        let _ = write!(
            html,
            r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title></head>
<body style="margin:0;padding:24px;background:#f5f3ff;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif">
<div style="max-width:560px;margin:0 auto;background:#ffffff;border-radius:16px;padding:32px">
<h1 style="margin:0 0 16px;font-size:24px;color:#6d28d9">{heading_en}</h1>
{en}
<hr style="border:none;border-top:1px solid #e5e7eb;margin:24px 0">
<h2 style="margin:0 0 16px;font-size:20px;color:#6d28d9">{heading_ur}</h2>
{ur}
<p style="margin:24px 0 0;font-size:14px;color:#6b7280">Button not working? Copy this link: <a href="{href}" style="color:#6d28d9;word-break:break-all">{href}</a></p>
<p style="margin:24px 0 0;font-size:16px;color:#1f2937">Cheers,<br>Team {product}<br><a href="{site}" style="color:#6d28d9">{site}</a></p>
<p style="margin:24px 0 0;font-size:12px;color:#6b7280">{footer}</p>
</div></body></html>"#,
            title = h(&self.subject),
            heading_en = h(self.heading_en),
            heading_ur = h(self.heading_ur),
            en = section("Hi", &self.body_en, self.button_en, self.note_en),
            ur = section(
                "Assalam-o-Alaikum",
                &self.body_ur,
                self.button_ur,
                self.note_ur
            ),
            href = h(link),
            footer = h(&self.footer),
        );
        html
    }
}

/// Escapes `& < > " '` for HTML text and attribute values.
pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(to: &'a Email, name: Option<&'a str>) -> EmailContext<'a> {
        EmailContext {
            to,
            name,
            product: "DealPakki",
            site: "http://localhost:3000",
        }
    }

    #[test]
    fn verify_email_has_link_in_both_languages() {
        let to = Email::parse("team@chai.pk").unwrap();
        let link = "http://localhost:3000/verify-email?token=abc";
        let email = verify_email(&ctx(&to, Some("Chai Co.")), link);
        assert_eq!(email.to.as_str(), "team@chai.pk");
        assert_eq!(email.subject, "Confirm your email for DealPakki");
        assert!(email.text_body.contains("Hi Chai Co.!"));
        assert!(email.text_body.contains("Assalam-o-Alaikum Chai Co.!"));
        assert_eq!(email.text_body.matches(link).count(), 2);
        assert!(email.text_body.contains("24 hours"));
        assert!(email.text_body.contains("24 ghante"));
        let html = email.html_body.unwrap();
        assert!(html.contains(r#"href="http://localhost:3000/verify-email?token=abc""#));
    }

    #[test]
    fn owner_messages_escape_the_owner_text() {
        let to = Email::parse("team@chai.pk").unwrap();
        let email = owner_message(
            &ctx(&to, Some("Chai <Co>")),
            OwnerMessageKind::FinalWarning,
            "About <your> reviews",
            "Line one & <b>two</b>\nline three\n\nSecond paragraph",
        );
        assert_eq!(email.subject, "About <your> reviews");
        assert!(email.text_body.contains("Hi Chai <Co>!"));
        assert!(
            email
                .text_body
                .contains("Line one & <b>two</b>\nline three")
        );
        assert!(email.text_body.contains("final warning"));
        assert!(email.text_body.contains("aakhri warning"));
        let html = email.html_body.unwrap();
        assert!(html.contains("Line one &amp; &lt;b&gt;two&lt;/b&gt;<br>line three"));
        assert!(html.contains(">Second paragraph</p>"));
        assert!(html.contains("Hi Chai &lt;Co&gt;!"));
        assert!(html.contains("<title>About &lt;your&gt; reviews</title>"));
        assert!(!html.contains("<b>two"));
        let info = owner_message(
            &ctx(&to, None),
            OwnerMessageKind::Info,
            "Hello",
            "Just a note here.",
        );
        assert!(!info.text_body.contains("warning"));
        assert!(info.text_body.contains("Hi!"));
    }

    #[test]
    fn reset_email_mentions_one_hour() {
        let to = Email::parse("team@chai.pk").unwrap();
        let email = password_reset(&ctx(&to, None), "http://x.pk/reset-password?token=t");
        assert_eq!(email.subject, "Reset your DealPakki password");
        assert!(email.text_body.starts_with("Hi!\n"));
        assert!(email.text_body.contains("1 hour"));
        assert!(email.text_body.contains("1 ghante"));
        assert!(
            email
                .text_body
                .contains("http://x.pk/reset-password?token=t")
        );
    }

    #[test]
    fn names_are_escaped_in_html() {
        let to = Email::parse("brand@example.com").unwrap();
        let email = verify_email(
            &ctx(&to, Some("<script>alert(1)</script> & Co")),
            "http://localhost:3000/verify-email?token=a&b",
        );
        let html = email.html_body.unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; Co"));
        assert!(html.contains("token=a&amp;b"));
        assert!(email.text_body.contains("<script>alert(1)</script> & Co"));
    }

    #[test]
    fn pass_expiring_names_the_pass_and_date() {
        let to = Email::parse("team@chai.pk").unwrap();
        let link = "http://localhost:3000/brand/billing";
        let email = pass_expiring(
            &ctx(&to, Some("Chai Co.")),
            ExpiringPass::Brand,
            "5 Dec 2026",
            link,
        );
        assert_eq!(email.subject, "Your Brand Pass ends on 5 Dec 2026");
        assert!(
            email
                .text_body
                .contains("Your Brand Pass ends on 5 Dec 2026 (Pakistan time).")
        );
        assert!(
            email
                .text_body
                .contains("Aap ka Brand Pass 5 Dec 2026 (Pakistan time) ko khatam ho jaye ga.")
        );
        assert_eq!(email.text_body.matches(link).count(), 2);
        let creator = pass_expiring(&ctx(&to, None), ExpiringPass::Creator, "1 Jan 2027", link);
        assert!(creator.subject.contains("Creator Pass"));
        assert!(creator.text_body.contains("search boost"));
    }

    #[test]
    fn offer_emails_carry_the_deal() {
        let to = Email::parse("team@chai.pk").unwrap();
        let facts = OfferFacts {
            title: "Winter <lawn> launch",
            counterpart: "Noor Threads",
        };
        let link = "http://localhost:3000/creator/deals/1";
        let received = offer_received(
            &ctx(&to, Some("Ayesha")),
            &facts,
            "Rs 25,000",
            "5 Dec 2026",
            link,
        );
        assert_eq!(
            received.subject,
            "New offer from Noor Threads: Winter <lawn> launch"
        );
        assert!(received.text_body.contains("Rs 25,000"));
        assert!(received.text_body.contains("5 Dec 2026"));
        assert!(received.text_body.contains("offer bheja hai"));
        assert_eq!(received.text_body.matches(link).count(), 2);
        let html = received.html_body.unwrap();
        assert!(html.contains("Winter &lt;lawn&gt; launch"));
        assert!(!html.contains("<lawn>"));

        let facts = OfferFacts {
            title: "Winter lawn launch",
            counterpart: "Ayesha Tariq",
        };
        let accepted = offer_accepted(&ctx(&to, None), &facts, link);
        assert!(accepted.subject.contains("accepted"));
        assert!(accepted.text_body.contains("accept kar liya"));
        let declined = offer_declined(&ctx(&to, None), &facts, Some("Busy <this> month"), link);
        assert!(declined.text_body.contains("Busy <this> month"));
        assert!(declined.text_body.contains("refunded the Spark"));
        assert!(declined.text_body.contains("wapas aa gaya"));
        assert!(
            declined
                .html_body
                .unwrap()
                .contains("Busy &lt;this&gt; month")
        );
        let declined = offer_declined(&ctx(&to, None), &facts, None, link);
        assert!(!declined.text_body.contains("Their note"));
        let expired = offer_expired(&ctx(&to, None), &facts, link);
        assert!(expired.subject.contains("expired"));
        assert!(expired.text_body.contains("72 hours"));
        assert!(expired.text_body.contains("72 ghante"));
    }

    #[test]
    fn copy_has_no_em_dashes() {
        let to = Email::parse("brand@example.com").unwrap();
        let facts = OfferFacts {
            title: "T",
            counterpart: "C",
        };
        for email in [
            verify_email(&ctx(&to, None), "http://l/v"),
            verify_creator_email(&ctx(&to, None), "http://l/v"),
            password_reset(&ctx(&to, None), "http://l/r"),
            pass_expiring(
                &ctx(&to, None),
                ExpiringPass::Brand,
                "5 Dec 2026",
                "http://l/b",
            ),
            pass_expiring(
                &ctx(&to, None),
                ExpiringPass::Creator,
                "5 Dec 2026",
                "http://l/b",
            ),
            offer_received(&ctx(&to, None), &facts, "Rs 1", "5 Dec 2026", "http://l/d"),
            offer_accepted(&ctx(&to, None), &facts, "http://l/d"),
            offer_declined(&ctx(&to, None), &facts, Some("no"), "http://l/d"),
            offer_expired(&ctx(&to, None), &facts, "http://l/d"),
            deliverable_submitted(&ctx(&to, None), &facts, "https://i/p/x/", "http://l/d"),
            revision_requested(&ctx(&to, None), &facts, "n", "http://l/d"),
            deliverable_approved(&ctx(&to, None), &facts, false, "5 Dec 2026", "http://l/d"),
            deliverable_approved(&ctx(&to, None), &facts, true, "5 Dec 2026", "http://l/d"),
            payment_marked(
                &ctx(&to, None),
                &facts,
                false,
                "Rs 1",
                Some("r"),
                "http://l/d",
            ),
            payment_marked(&ctx(&to, None), &facts, true, "Barter", None, "http://l/d"),
            deal_completed(&ctx(&to, None), &facts, "http://l/d"),
            review_received(&ctx(&to, None), &facts, 5, Some("c"), "http://l/d"),
            dispute_resolved(&ctx(&to, None), &facts, true, "n", "http://l/d"),
            dispute_resolved(&ctx(&to, None), &facts, false, "n", "http://l/d"),
            payment_late(
                &ctx(&to, None),
                &facts,
                false,
                "Rs 1",
                "5 Dec 2026",
                2,
                "http://l/d",
            ),
            payment_late(
                &ctx(&to, None),
                &facts,
                true,
                "Barter",
                "5 Dec 2026",
                1,
                "http://l/d",
            ),
        ] {
            assert!(!email.text_body.contains('\u{2014}'));
            assert!(!email.html_body.unwrap().contains('\u{2014}'));
        }
    }

    #[test]
    fn dispute_resolved_names_the_outcome() {
        let to = Email::parse("team@chai.pk").unwrap();
        let facts = OfferFacts {
            title: "Road trip <reel>",
            counterpart: "Masala Box",
        };
        let link = "http://localhost:3000/creator/deals/1";
        let completed =
            dispute_resolved(&ctx(&to, None), &facts, true, "The reel is back up.", link);
        assert_eq!(completed.subject, "Dispute resolved: Road trip <reel>");
        assert!(completed.text_body.contains("closed it as completed"));
        assert!(
            completed
                .text_body
                .contains("Note from our team: The reel is back up.")
        );
        assert!(
            completed
                .text_body
                .contains("Team ka note: The reel is back up.")
        );
        assert!(
            completed
                .text_body
                .contains("leave a review for Masala Box")
        );
        assert_eq!(completed.text_body.matches(link).count(), 2);
        assert!(
            completed
                .html_body
                .unwrap()
                .contains("Road trip &lt;reel&gt;")
        );
        let cancelled = dispute_resolved(&ctx(&to, None), &facts, false, "Refunded.", link);
        assert!(cancelled.text_body.contains("closed it as cancelled"));
        assert!(cancelled.text_body.contains("cancel kar ke"));
    }

    #[test]
    fn delivery_and_trust_emails() {
        let to = Email::parse("team@chai.pk").unwrap();
        let link = "http://localhost:3000/brand/deals/1";
        let to_brand = OfferFacts {
            title: "Winter <lawn>",
            counterpart: "Ayesha Tariq",
        };
        let submitted = deliverable_submitted(
            &ctx(&to, None),
            &to_brand,
            "https://www.instagram.com/reel/C0deAbc123x/",
            link,
        );
        assert_eq!(
            submitted.subject,
            "Ayesha Tariq submitted their post: Winter <lawn>"
        );
        assert!(
            submitted
                .text_body
                .contains("https://www.instagram.com/reel/C0deAbc123x/")
        );
        assert!(submitted.text_body.contains("post kar di hai"));
        assert_eq!(submitted.text_body.matches(link).count(), 2);
        assert!(submitted.html_body.unwrap().contains("Winter &lt;lawn&gt;"));

        let to_creator = OfferFacts {
            title: "Winter lawn",
            counterpart: "Noor Threads",
        };
        let revision = revision_requested(&ctx(&to, None), &to_creator, "Show the <label>", link);
        assert!(revision.subject.contains("asked for changes"));
        assert!(revision.text_body.contains("\"Show the <label>\""));
        assert!(
            revision
                .html_body
                .unwrap()
                .contains("Show the &lt;label&gt;")
        );
        let approved =
            deliverable_approved(&ctx(&to, None), &to_creator, false, "30 Dec 2026", link);
        assert!(
            approved
                .text_body
                .contains("your payment is due by 30 Dec 2026")
        );
        assert!(approved.text_body.contains("payment 30 Dec 2026 tak"));
        let barter = deliverable_approved(&ctx(&to, None), &to_creator, true, "30 Dec 2026", link);
        assert!(barter.text_body.contains("the product is due by"));

        let marked = payment_marked(
            &ctx(&to, None),
            &to_creator,
            false,
            "Rs 25,000",
            Some("IBFT 4411"),
            link,
        );
        assert!(marked.subject.contains("marked your payment as sent"));
        assert!(marked.text_body.contains("(Rs 25,000)"));
        assert!(marked.text_body.contains("Reference: IBFT 4411"));
        let delivered = payment_marked(&ctx(&to, None), &to_creator, true, "x", None, link);
        assert!(delivered.subject.contains("sent your product"));
        assert!(!delivered.text_body.contains("Reference"));

        let completed = deal_completed(&ctx(&to, None), &to_creator, link);
        assert_eq!(completed.subject, "Deal completed: Winter lawn");
        assert!(completed.text_body.contains("rate Noor Threads"));
        assert!(completed.text_body.contains("mukammal"));

        let review = review_received(&ctx(&to, None), &to_brand, 4, Some("Fast & friendly"), link);
        assert_eq!(review.subject, "Ayesha Tariq left you a review");
        assert!(review.text_body.contains("rated you 4 out of 5"));
        assert!(review.text_body.contains("\"Fast & friendly\""));
        assert!(review.html_body.unwrap().contains("Fast &amp; friendly"));
        let no_comment = review_received(&ctx(&to, None), &to_brand, 5, None, link);
        // Only the title is quoted (once per language) without a comment.
        assert_eq!(no_comment.text_body.matches('"').count(), 4);

        let late = payment_late(
            &ctx(&to, Some("Byte Bazaar")),
            &to_brand,
            false,
            "Rs 9,000",
            "1 Dec 2026",
            3,
            link,
        );
        assert_eq!(late.subject, "Payment overdue: Winter <lawn>");
        assert!(late.text_body.contains("Payment of Rs 9,000 "));
        assert!(late.text_body.contains("(3 days ago)"));
        assert!(late.text_body.contains("(3 din pehle)"));
        assert!(late.text_body.contains("Hi Byte Bazaar!"));
        let one_day = payment_late(&ctx(&to, None), &to_brand, true, "x", "1 Dec 2026", 1, link);
        assert!(one_day.subject.starts_with("Product overdue"));
        assert!(one_day.text_body.contains("(1 day ago)"));
    }
}
