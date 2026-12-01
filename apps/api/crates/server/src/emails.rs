//! Transactional email content.
//!
//! Copy is bilingual (English, then Roman Urdu) in a friendly, casual tone.
//! Every user-supplied value is HTML-escaped before it reaches the HTML part.

use std::fmt::Write as _;

use domain::Role;
use domain::waitlist::NewWaitlistEntry;
use integrations::OutgoingEmail;
use url::Url;

/// Confirmation sent once, when an email address first joins the waitlist.
pub fn waitlist_confirmation(entry: &NewWaitlistEntry, product: &str, site: &Url) -> OutgoingEmail {
    let copy = WaitlistCopy::new(entry, product, site);
    OutgoingEmail {
        to: entry.email.clone(),
        subject: copy.subject(),
        text_body: copy.text(),
        html_body: Some(copy.html()),
    }
}

/// The variable parts of the waitlist confirmation (all raw, unescaped text).
struct WaitlistCopy<'a> {
    product: &'a str,
    site: &'a str,
    /// `" @handle"`, `" Brand Name"` or empty.
    greeting: String,
    role_line_en: String,
    role_line_ur: String,
}

const PITCH_EN: &str = "We're building the easiest way for Pakistani creators and brands to find each other and lock in deals. No awkward DMs, no endless follow-ups, no ghosting.";
const PITCH_UR: &str = "Hum Pakistani creators aur brands ke liye sab se aasaan tareeqa bana rahe hain ek doosre ko dhoondne aur deals pakki karne ka. Na awkward DMs, na baar baar follow-ups, na ghosting.";
const NEXT_EN: &str = "We'll email you the moment early access opens. Keep an eye on your inbox!";
const NEXT_UR: &str =
    "Jaise hi early access khulega, hum aap ko foran email karenge. Inbox check karte rehna!";

impl<'a> WaitlistCopy<'a> {
    fn new(entry: &NewWaitlistEntry, product: &'a str, site: &'a Url) -> Self {
        let (name, role_line_en, role_line_ur) = match entry.role {
            Role::Creator => {
                let handle = entry
                    .instagram_handle
                    .as_deref()
                    .map(|h| format!("@{h}"))
                    .unwrap_or_default();
                (
                    handle.clone(),
                    format!(
                        "Your handle {handle} is saved. Get ready to get paid for the content you already love making."
                    ),
                    format!(
                        "Aap ka handle {handle} save ho gaya hai. Tayyar ho jao, jo content aap pehle se bana rahe ho, ab us ke paise bhi milenge."
                    ),
                )
            }
            Role::Brand => {
                let brand = entry.brand_name.clone().unwrap_or_default();
                (
                    brand.clone(),
                    format!(
                        "We've saved {brand}. Get ready to team up with micro-influencers whose followers actually trust them."
                    ),
                    format!(
                        "{brand} save ho gaya hai. Tayyar ho jaiye un micro-influencers ke saath kaam karne ke liye jin par un ke followers sach mein bharosa karte hain."
                    ),
                )
            }
        };
        Self {
            product,
            site: site.as_str().trim_end_matches('/'),
            greeting: if name.is_empty() {
                name
            } else {
                format!(" {name}")
            },
            role_line_en,
            role_line_ur,
        }
    }

    fn subject(&self) -> String {
        format!("You're in! {} waitlist confirmed", self.product)
    }

    fn footer(&self) -> String {
        format!(
            "You got this email because this address joined the waitlist at {}. Not you? Just ignore it and you won't hear from us again.",
            self.site
        )
    }

    fn text(&self) -> String {
        let Self {
            product,
            site,
            greeting,
            role_line_en,
            role_line_ur,
        } = self;
        let footer = self.footer();
        format!(
            "Hey{greeting}!\n\n\
             You're officially on the {product} waitlist. Big things are loading.\n\n\
             {PITCH_EN}\n\n{role_line_en}\n\n{NEXT_EN}\n\n\
             ----------------------------------------\n\n\
             Assalam-o-Alaikum{greeting}!\n\n\
             Aap officially {product} ki waitlist par hain. Kuch bara aa raha hai.\n\n\
             {PITCH_UR}\n\n{role_line_ur}\n\n{NEXT_UR}\n\n\
             Cheers,\nTeam {product}\n{site}\n\n--\n{footer}\n"
        )
    }

    fn html(&self) -> String {
        let h = escape_html;
        let p = |body: &str| {
            format!(
                r#"<p style="margin:0 0 16px;font-size:16px;line-height:1.5;color:#1f2937">{body}</p>"#
            )
        };
        let (product, site, greeting) = (h(self.product), h(self.site), h(&self.greeting));
        let mut html = String::new();
        let _ = write!(
            html,
            r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title></head>
<body style="margin:0;padding:24px;background:#f5f3ff;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif">
<div style="max-width:560px;margin:0 auto;background:#ffffff;border-radius:16px;padding:32px">
<h1 style="margin:0 0 16px;font-size:24px;color:#6d28d9">You're in!</h1>
{en}
<hr style="border:none;border-top:1px solid #e5e7eb;margin:24px 0">
<h2 style="margin:0 0 16px;font-size:20px;color:#6d28d9">Aap list mein hain!</h2>
{ur}
<p style="margin:24px 0 0;font-size:16px;color:#1f2937">Cheers,<br>Team {product}<br><a href="{site}" style="color:#6d28d9">{site}</a></p>
<p style="margin:24px 0 0;font-size:12px;color:#6b7280">{footer}</p>
</div></body></html>"#,
            title = h(&self.subject()),
            footer = h(&self.footer()),
            en = [
                p(&format!("Hey{greeting}!")),
                p(&format!(
                    "You're officially on the {product} waitlist. Big things are loading."
                )),
                p(&h(PITCH_EN)),
                p(&h(&self.role_line_en)),
                p(&h(NEXT_EN)),
            ]
            .concat(),
            ur = [
                p(&format!("Assalam-o-Alaikum{greeting}!")),
                p(&format!(
                    "Aap officially {product} ki waitlist par hain. Kuch bara aa raha hai."
                )),
                p(&h(PITCH_UR)),
                p(&h(&self.role_line_ur)),
                p(&h(NEXT_UR)),
            ]
            .concat(),
        );
        html
    }
}

fn escape_html(raw: &str) -> String {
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
    use domain::Email;

    use super::*;

    fn site() -> Url {
        Url::parse("http://localhost:3000/").unwrap()
    }

    #[test]
    fn brand_names_are_escaped_in_html() {
        let entry = NewWaitlistEntry {
            email: Email::parse("brand@example.com").unwrap(),
            role: Role::Brand,
            instagram_handle: None,
            brand_name: Some("<script>alert(1)</script> & Co".into()),
            city: None,
        };
        let email = waitlist_confirmation(&entry, "DealPakki", &site());
        let html = email.html_body.unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; Co"));
        assert!(
            email
                .text_body
                .contains("<script>alert(1)</script> & Co save ho gaya hai")
        );
        assert_eq!(email.to.as_str(), "brand@example.com");
    }

    #[test]
    fn creator_email_mentions_handle_in_both_languages() {
        let entry = NewWaitlistEntry {
            email: Email::parse("sana@example.com").unwrap(),
            role: Role::Creator,
            instagram_handle: Some("sana.styles".into()),
            brand_name: None,
            city: None,
        };
        let email = waitlist_confirmation(&entry, "DealPakki", &site());
        assert!(email.subject.contains("waitlist"));
        assert!(email.text_body.contains("Hey @sana.styles!"));
        assert!(
            email
                .text_body
                .contains("Aap ka handle @sana.styles save ho gaya hai")
        );
        assert!(email.text_body.contains("http://localhost:3000\n"));
    }
}
