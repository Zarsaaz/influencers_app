//! The shared HTML frame of every email, in the website's solid light theme: a cream
//! page, a card with a 2px ink border and a hard ink shadow, an ink header with the
//! logo, a headline on a solid colour fill, volt buttons, the Roman Urdu part on its
//! own lilac block, and ink text on every bright fill.
//!
//! Email clients render HTML like browsers from long ago, so this is old-fashioned on
//! purpose:
//! - Layout is nested `role="presentation"` tables with every style inline and
//!   `bgcolor` next to `background-color`, in a 600px column (plus a fixed-width
//!   table for Outlook, which ignores `max-width`).
//! - No web fonts: each stack starts with the site's font for anyone who has it and
//!   falls back to system fonts. No `box-shadow`, gradients, background images or JS.
//! - The `<style>` blocks only add enhancements: the phone layout, Apple Mail's data
//!   detectors and Outlook's font fallbacks. Without them the email still reads well.
//!
//! Hard offset shadows are tables too, see [`shadowed`].
//!
//! Functions take raw text and escape it, except parameters named `html`.

use std::fmt::Write as _;

use super::escape_html as h;

// Light-theme tokens from `apps/web/src/app/globals.css`.
const INK: &str = "#0b0a10";
/// Page background.
const CREAM: &str = "#f5f0e6";
/// The card.
pub(super) const SURFACE: &str = "#fffcf5";
/// `surface-2`: inner wells (facts, quoted messages) and neutral headlines.
const SAND: &str = "#ece4d3";
/// Secondary text: 6.6:1 on cream, 7.3:1 on the card, 6:1 on sand. Never on lilac.
const MUTED: &str = "#57516a";
/// `accent-text` on light: links and the wordmark's "seal" (6:1 on the card).
const VIOLET: &str = "#5a3df0";
const VOLT: &str = "#d4ff3a";
const PINK: &str = "#ff5cc8";
/// The Roman Urdu block. Ink text only (muted and violet fail contrast here).
pub(super) const LILAC: &str = "#b9a8ff";
const CHAI: &str = "#ff9a3c";

const DISPLAY_FONT: &str = "'Bricolage Grotesque','Arial Black','Helvetica Neue',Arial,sans-serif";
const BODY_FONT: &str = "-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,'Helvetica Neue',Helvetica,Arial,sans-serif";
const SERIF_FONT: &str = "Georgia,'Times New Roman',serif";
const MONO_FONT: &str = "ui-monospace,Menlo,Consolas,'Courier New',monospace";

/// Attributes of every layout table.
const TABLE: &str = r#"role="presentation" cellpadding="0" cellspacing="0" border="0""#;

/// The headline fill, by what the email is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// News, next steps and good outcomes.
    #[default]
    Volt,
    /// Warnings and overdue payments.
    Chai,
    /// Final warnings.
    Pink,
    /// Neutral endings: declined, expired, cancelled.
    Sand,
}

impl Tone {
    const fn fill(self) -> &'static str {
        match self {
            Self::Volt => VOLT,
            Self::Chai => CHAI,
            Self::Pink => PINK,
            Self::Sand => SAND,
        }
    }
}

/// How a fact's value is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactKind {
    Text,
    /// Amounts, dates, references: monospace, like numbers on the site.
    Number,
    /// A URL, shown as a link.
    Link,
}

/// One line of the facts box (`Deal`, `Amount`, `Reply by`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub label: &'static str,
    pub value: String,
    pub kind: FactKind,
}

impl Fact {
    pub fn text(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            kind: FactKind::Text,
        }
    }

    pub fn number(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            kind: FactKind::Number,
        }
    }

    pub fn link(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            kind: FactKind::Link,
        }
    }

    /// A compensation summary: monospace when it has an amount (`Rs 25,000`,
    /// `Rs 9,000 + product`), plain text otherwise (`Barter (product)`).
    pub fn amount(label: &'static str, value: impl Into<String>) -> Self {
        let value = value.into();
        if value.chars().any(|c| c.is_ascii_digit()) {
            Self::number(label, value)
        } else {
            Self::text(label, value)
        }
    }
}

/// Everything around an email's own content.
pub struct Frame<'a> {
    /// The `<title>` (the subject).
    pub subject: &'a str,
    /// The hidden first line that inboxes show next to the subject.
    pub preheader: &'a str,
    pub tone: Tone,
    /// A short label next to the logo, in the tone's colour (warnings, outcomes).
    pub chip: Option<&'a str>,
    /// The big headline.
    pub heading: &'a str,
    /// The card's rows below the headline ([`section`], [`urdu_block`], [`closing`]).
    pub rows_html: &'a str,
    /// Why the reader got this email.
    pub footer: &'a str,
    /// Public website URL (`APP_BASE_URL`), without a trailing slash.
    pub site: &'a str,
}

/// The complete HTML document. The logo mark is decorative (`alt=""`): the wordmark
/// beside it is real text, so the name still reads with images off and isn't read twice.
pub fn page(frame: &Frame<'_>) -> String {
    let site = h(frame.site);
    let logo = h(&format!("{}/apple-icon.png", frame.site));
    let site_label = h(frame
        .site
        .trim_start_matches("https://")
        .trim_start_matches("http://"));
    let chip_cell = frame.chip.map_or_else(String::new, |label| {
        format!(
            r#"<td align="right" valign="middle" style="padding-left:12px;">{}</td>"#,
            chip(label, frame.tone.fill())
        )
    });
    let fill = frame.tone.fill();
    let header = format!(
        r#"<tr><td class="dp-px" bgcolor="{INK}" style="background-color:{INK};padding:16px 40px;"><table {TABLE} width="100%"><tr><td width="48" valign="middle" style="width:48px;"><img src="{logo}" width="48" height="48" alt="" style="display:block;width:48px;height:48px;border:0;outline:none;text-decoration:none;"></td><td valign="middle" style="padding-left:10px;"><a href="{site}" style="text-decoration:none;color:{CREAM};"><span class="dp-display" style="font-family:{DISPLAY_FONT};font-size:26px;line-height:30px;font-weight:800;letter-spacing:-1px;color:{CREAM};">collab</span><span class="dp-serif" style="font-family:{SERIF_FONT};font-size:28px;line-height:30px;font-style:italic;font-weight:400;color:{VOLT};">seal</span></a></td>{chip_cell}</tr></table></td></tr>"#
    );
    let hero = format!(
        r#"<tr><td class="dp-px" bgcolor="{fill}" style="background-color:{fill};border-bottom:2px solid {INK};padding:30px 40px 28px;"><h1 class="dp-display dp-h1" style="margin:0;font-family:{DISPLAY_FONT};font-size:36px;line-height:40px;font-weight:800;letter-spacing:-1px;color:{INK};mso-line-height-rule:exactly;">{heading}</h1></td></tr>"#,
        heading = h(frame.heading),
    );
    let card = shadowed(
        &format!(
            r#"<td bgcolor="{SURFACE}" style="border:2px solid {INK};background-color:{SURFACE};"><table {TABLE} width="100%">{header}{hero}{rows}</table></td>"#,
            rows = frame.rows_html,
        ),
        6,
        INK,
        CREAM,
        r#" width="100%""#,
    );
    let footer = format!(
        r#"<tr><td style="padding:28px 6px 0;"><p style="margin:0 0 8px;line-height:24px;"><span class="dp-display" style="font-family:{DISPLAY_FONT};font-size:20px;line-height:24px;font-weight:800;letter-spacing:-0.5px;color:{INK};">collab</span><span class="dp-serif" style="font-family:{SERIF_FONT};font-size:22px;line-height:24px;font-style:italic;font-weight:400;color:{VIOLET};">seal</span></p><p style="margin:0 0 12px;font-family:{BODY_FONT};font-size:14px;line-height:20px;color:{MUTED};">Small following. Big deals. <a href="{site}" style="color:{VIOLET};text-decoration:underline;">{site_label}</a></p><p style="margin:0;font-family:{BODY_FONT};font-size:13px;line-height:20px;color:{MUTED};">{reason}</p></td></tr>"#,
        reason = h(frame.footer),
    );
    format!(
        r#"<!doctype html>
<html lang="en" dir="ltr" xmlns="http://www.w3.org/1999/xhtml" xmlns:o="urn:schemas-microsoft-com:office:office">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="X-UA-Compatible" content="IE=edge">
<meta name="x-apple-disable-message-reformatting">
<meta name="format-detection" content="telephone=no,date=no,address=no,email=no,url=no">
<meta name="color-scheme" content="light">
<meta name="supported-color-schemes" content="light">
<title>{title}</title>
<!--[if mso]><noscript><xml><o:OfficeDocumentSettings><o:AllowPNG/><o:PixelsPerInch>96</o:PixelsPerInch></o:OfficeDocumentSettings></xml></noscript><![endif]-->
<!--[if mso]><style>table,td,p,a,span,h1,h2{{font-family:'Segoe UI',Arial,sans-serif !important}}.dp-display{{font-family:'Arial Black',Arial,sans-serif !important}}.dp-serif{{font-family:Georgia,serif !important}}.dp-mono{{font-family:Consolas,'Courier New',monospace !important}}</style><![endif]-->
<style>
@media only screen and (max-width:620px){{
.dp-outer{{padding:16px 10px 28px !important}}
.dp-px{{padding-left:22px !important;padding-right:22px !important}}
.dp-h1{{font-size:30px !important;line-height:34px !important}}
.dp-h2{{font-size:24px !important;line-height:28px !important}}
.dp-btn{{width:100% !important}}
.dp-btn a{{display:block !important;text-align:center !important}}
}}
</style>
<style>
:root{{color-scheme:light;supported-color-schemes:light}}
a[x-apple-data-detectors]{{color:inherit !important;text-decoration:none !important;font-size:inherit !important;font-family:inherit !important;font-weight:inherit !important;line-height:inherit !important}}
</style>
</head>
<body style="margin:0;padding:0;width:100%;background-color:{CREAM};-webkit-text-size-adjust:100%;-ms-text-size-adjust:100%;" bgcolor="{CREAM}">
<div style="display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;color:{CREAM};">{preheader}{filler}</div>
<table {TABLE} width="100%" bgcolor="{CREAM}" style="background-color:{CREAM};"><tr><td class="dp-outer" align="center" style="padding:32px 16px 40px;">
<!--[if mso]><table {TABLE} width="600" align="center"><tr><td><![endif]-->
<table {TABLE} width="100%" style="max-width:600px;"><tr><td>{card}</td></tr>{footer}</table>
<!--[if mso]></td></tr></table><![endif]-->
</td></tr></table>
</body>
</html>
"#,
        title = h(frame.subject),
        preheader = h(frame.preheader),
        // Keeps inboxes from filling the preview with the body text after the preheader.
        filler = "&#847;&zwnj;&nbsp;".repeat(40),
    )
}

/// A card row on the card's own colour (the English part, the owner's message).
pub fn section(html: &str) -> String {
    format!(
        r#"<tr><td class="dp-px" bgcolor="{SURFACE}" style="background-color:{SURFACE};padding:32px 40px 8px;">{html}</td></tr>"#
    )
}

/// The Roman Urdu part: its own solid lilac block between ink rules.
pub fn urdu_block(html: &str) -> String {
    format!(
        r#"<tr><td class="dp-px" bgcolor="{LILAC}" style="background-color:{LILAC};border-top:2px solid {INK};border-bottom:2px solid {INK};padding:32px 40px 8px;">{html}</td></tr>"#
    )
}

/// The card's last row: `html` (the owner's message), the copy-this-link fallback (when
/// there is a button) and the sign-off.
pub fn closing(html: &str, link: Option<&str>, product: &str) -> String {
    let fallback = link.map_or_else(String::new, |link| {
        format!(
            r#"<p style="margin:0 0 6px;font-family:{BODY_FONT};font-size:14px;line-height:20px;color:{MUTED};">Button not working? Copy this link into your browser.<br>Button na chale to yeh link browser mein paste karein.</p><p style="margin:0 0 24px;font-family:{BODY_FONT};font-size:14px;line-height:20px;word-break:break-all;"><a href="{href}" style="color:{VIOLET};text-decoration:underline;word-break:break-all;">{href}</a></p>"#,
            href = h(link),
        )
    });
    format!(
        r#"<tr><td class="dp-px" bgcolor="{SURFACE}" style="background-color:{SURFACE};padding:28px 40px 32px;">{html}{fallback}<p style="margin:0;font-family:{BODY_FONT};font-size:16px;line-height:24px;color:{INK};">Cheers,<br><strong style="font-weight:700;">Team {product}</strong></p></td></tr>"#,
        product = h(product),
    )
}

/// The Roman Urdu headline.
pub fn heading2(text: &str) -> String {
    format!(
        r#"<h2 class="dp-display dp-h2" style="margin:0 0 16px;font-family:{DISPLAY_FONT};font-size:28px;line-height:32px;font-weight:800;letter-spacing:-0.5px;color:{INK};mso-line-height-rule:exactly;">{text}</h2>"#,
        text = h(text),
    )
}

/// "Hi Ayesha!" and "Assalam-o-Alaikum Ayesha!".
pub fn greeting(text: &str) -> String {
    format!(
        r#"<p style="margin:0 0 16px;font-family:{BODY_FONT};font-size:18px;line-height:26px;font-weight:700;color:{INK};">{text}</p>"#,
        text = h(text),
    )
}

pub fn paragraph(text: &str) -> String {
    paragraph_html(&h(text))
}

/// A body paragraph whose text is already escaped (it may hold `<br>`).
pub fn paragraph_html(html: &str) -> String {
    format!(
        r#"<p style="margin:0 0 16px;font-family:{BODY_FONT};font-size:16px;line-height:24px;color:{INK};">{html}</p>"#
    )
}

/// The small print under a button: muted on the card, ink on lilac.
pub fn note(text: &str, on: &str) -> String {
    let color = if on == LILAC { INK } else { MUTED };
    format!(
        r#"<p style="margin:0 0 24px;font-family:{BODY_FONT};font-size:14px;line-height:21px;color:{color};">{text}</p>"#,
        text = h(text),
    )
}

/// The deal at a glance: label and value rows in a sand box with an ink border.
pub fn facts(facts: &[Fact]) -> String {
    let last = facts.len().saturating_sub(1);
    let mut rows = String::new();
    for (i, fact) in facts.iter().enumerate() {
        let top = if i == 0 { 14 } else { 6 };
        let bottom = if i == last { 14 } else { 6 };
        let value = h(&fact.value);
        let value = match fact.kind {
            FactKind::Text => format!(
                r#"<span style="font-family:{BODY_FONT};font-size:15px;line-height:22px;font-weight:700;color:{INK};">{value}</span>"#
            ),
            FactKind::Number => format!(
                r#"<span class="dp-mono" style="font-family:{MONO_FONT};font-size:15px;line-height:22px;font-weight:700;color:{INK};">{value}</span>"#
            ),
            FactKind::Link => format!(
                r#"<a href="{value}" style="font-family:{BODY_FONT};font-size:14px;line-height:22px;font-weight:700;color:{VIOLET};text-decoration:underline;word-break:break-all;">{value}</a>"#
            ),
        };
        let _ = write!(
            rows,
            r#"<tr><td width="34%" valign="top" style="width:34%;padding:{top}px 12px {bottom}px 16px;font-family:{BODY_FONT};font-size:14px;line-height:22px;color:{MUTED};">{label}</td><td valign="top" style="padding:{top}px 16px {bottom}px 0;">{value}</td></tr>"#,
            label = h(fact.label),
        );
    }
    format!(
        r#"<table {TABLE} width="100%"><tr><td style="padding:4px 0 24px;"><table {TABLE} width="100%" bgcolor="{SAND}" style="background-color:{SAND};border:2px solid {INK};">{rows}</table></td></tr></table>"#
    )
}

/// A quoted block for text someone wrote (the owner's message): sand well, ink border.
pub fn message_box(html: &str) -> String {
    format!(
        r#"<table {TABLE} width="100%"><tr><td style="padding:0 0 24px;"><table {TABLE} width="100%" bgcolor="{SAND}" style="background-color:{SAND};border:2px solid {INK};"><tr><td style="padding:20px 22px 4px;">{html}</td></tr></table></td></tr></table>"#
    )
}

/// The call to action: a volt button with an ink border and a 4px hard shadow; full
/// width on phones. `behind` is the colour it sits on (for the shadow's notches).
pub fn button(label: &str, href: &str, behind: &str) -> String {
    // Outlook ignores padding on links, so its cell gets `mso-padding-alt` instead;
    // everywhere else the padded link makes the whole button clickable.
    let cell = format!(
        r#"<td align="center" bgcolor="{VOLT}" style="background-color:{VOLT};border:2px solid {INK};mso-padding-alt:14px 28px;"><a href="{href}" style="display:inline-block;padding:14px 28px;font-family:{BODY_FONT};font-size:16px;line-height:20px;font-weight:700;color:{INK};text-decoration:none;mso-line-height-rule:exactly;">{label}</a></td>"#,
        href = h(href),
        label = h(label),
    );
    let button = shadowed(&cell, 4, INK, behind, r#" class="dp-btn""#);
    format!(
        r#"<table {TABLE} width="100%"><tr><td align="left" style="padding:4px 0 20px;">{button}</td></tr></table>"#
    )
}

/// A label chip on the ink header: tone fill, ink text, cream hard shadow (the site's
/// pop-shadow on dark).
fn chip(label: &str, fill: &str) -> String {
    let cell = format!(
        r#"<td bgcolor="{fill}" style="background-color:{fill};border:2px solid {INK};padding:5px 10px;font-family:{BODY_FONT};font-size:13px;line-height:16px;font-weight:700;color:{INK};white-space:nowrap;mso-line-height-rule:exactly;">{label}</td>"#,
        label = h(label),
    );
    shadowed(&cell, 3, CREAM, INK, "")
}

/// Wraps `cell` (a whole `<td>`) in a 2×2 table that draws a hard offset shadow
/// `offset` px right and down, like CSS `box-shadow: 6px 6px 0 ink`, which Gmail and
/// Outlook drop. The right column and the bottom row are filled with `shadow`; each
/// starts with an `offset` px square in `behind` (the colour under the box), so the
/// shadow begins offset instead of reading as a thick border.
fn shadowed(cell: &str, offset: u8, shadow: &str, behind: &str, table_attrs: &str) -> String {
    let notch = spacer(offset, behind);
    format!(
        r#"<table {TABLE}{table_attrs}><tr>{cell}<td width="{offset}" valign="top" bgcolor="{shadow}" style="width:{offset}px;background-color:{shadow};">{notch}</td></tr><tr><td valign="top" bgcolor="{shadow}" style="background-color:{shadow};font-size:{offset}px;line-height:{offset}px;mso-line-height-rule:exactly;">{notch}</td><td width="{offset}" height="{offset}" bgcolor="{shadow}" style="width:{offset}px;height:{offset}px;background-color:{shadow};font-size:{offset}px;line-height:{offset}px;mso-line-height-rule:exactly;">&nbsp;</td></tr></table>"#
    )
}

/// A `size`×`size` square of `color` that Outlook doesn't stretch.
fn spacer(size: u8, color: &str) -> String {
    format!(
        r#"<table {TABLE} width="{size}"><tr><td width="{size}" height="{size}" bgcolor="{color}" style="width:{size}px;height:{size}px;background-color:{color};font-size:{size}px;line-height:{size}px;mso-line-height-rule:exactly;">&nbsp;</td></tr></table>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_start_offset() {
        let html = shadowed("<td>box</td>", 4, INK, SURFACE, "");
        // Two notches in the colour behind the box, one corner, two ink strips.
        assert_eq!(html.matches(&format!(r#"bgcolor="{SURFACE}""#)).count(), 2);
        assert_eq!(html.matches(&format!(r#"bgcolor="{INK}""#)).count(), 3);
        assert!(html.contains(r#"<td>box</td><td width="4" valign="top""#));
    }

    #[test]
    fn amounts_are_mono_only_with_digits() {
        assert_eq!(Fact::amount("Offer", "Rs 25,000").kind, FactKind::Number);
        assert_eq!(
            Fact::amount("Offer", "Barter (product)").kind,
            FactKind::Text
        );
    }

    #[test]
    fn facts_and_buttons_escape_their_values() {
        let html = facts(&[
            Fact::text("Deal", "Lawn <launch> & more"),
            Fact::link("Post", "https://x.pk/?a=1&b=2"),
        ]);
        assert!(html.contains("Lawn &lt;launch&gt; &amp; more"));
        assert!(html.contains(r#"href="https://x.pk/?a=1&amp;b=2""#));
        let html = button("Go <now>", "https://x.pk/?a=1&b=2", SURFACE);
        assert!(html.contains("Go &lt;now&gt;"));
        assert!(html.contains(r#"href="https://x.pk/?a=1&amp;b=2""#));
        assert!(!html.contains("<now>"));
    }

    #[test]
    fn notes_on_lilac_are_ink() {
        assert!(note("n", LILAC).contains(&format!("color:{INK}")));
        assert!(note("n", SURFACE).contains(&format!("color:{MUTED}")));
    }
}
