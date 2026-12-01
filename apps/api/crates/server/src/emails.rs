//! Transactional email content and delivery.
//!
//! Copy is bilingual (English, then Roman Urdu) in a friendly, casual tone.
//! Every user-supplied value is HTML-escaped before it reaches the HTML part.
//! Emails are sent in the background (`state.background`) so a slow SMTP server
//! never delays the response.

use std::fmt::Write as _;
use std::time::Duration;

use domain::Email;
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
/// deal. `compensation` is a short summary such as `Rs 25,000.00` or `Barter (product)`;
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

/// Shared structure: English section, Roman Urdu section, one action link each.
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
            "Rs 25,000.00",
            "5 Dec 2026",
            link,
        );
        assert_eq!(
            received.subject,
            "New offer from Noor Threads: Winter <lawn> launch"
        );
        assert!(received.text_body.contains("Rs 25,000.00"));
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
            offer_received(
                &ctx(&to, None),
                &facts,
                "Rs 1.00",
                "5 Dec 2026",
                "http://l/d",
            ),
            offer_accepted(&ctx(&to, None), &facts, "http://l/d"),
            offer_declined(&ctx(&to, None), &facts, Some("no"), "http://l/d"),
            offer_expired(&ctx(&to, None), &facts, "http://l/d"),
        ] {
            assert!(!email.text_body.contains('\u{2014}'));
            assert!(!email.html_body.unwrap().contains('\u{2014}'));
        }
    }
}
