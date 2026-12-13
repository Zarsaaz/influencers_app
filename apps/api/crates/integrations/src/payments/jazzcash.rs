//! JazzCash hosted checkout ("Page Redirection", API version 1.1).
//!
//! **Needs sandbox verification with real credentials.** The field set and hash recipe
//! follow JazzCash's published integration guide and widely used open-source clients,
//! but have not yet been exercised against the JazzCash sandbox (SPEC §7, §16). Check
//! before going live: the field list and lengths, whether `ppmpf_1` is echoed back on
//! the return, and the response codes.
//!
//! Flow:
//! 1. [`JazzCashProvider::checkout`] builds the `pp_*` form; the web app auto-submits it
//!    (POST) to `JAZZCASH_ENDPOINT`.
//! 2. JazzCash posts the result back (from the buyer's browser) to
//!    `{APP_BASE_URL}/api/v1/payments/jazzcash/return` as
//!    `application/x-www-form-urlencoded`.
//! 3. [`JazzCashProvider::verify_callback`] recomputes `pp_SecureHash` (constant-time
//!    compare), checks the order reference, then maps `pp_ResponseCode == "000"` to paid.
//! 4. The browser delivered that result, so before anything is credited the API asks
//!    JazzCash itself: [`JazzCashProvider::inquire`] posts `pp_TxnRefNo`,
//!    `pp_MerchantID`, `pp_Password` and `pp_SecureHash` (same recipe) as JSON to the
//!    Status Inquiry API (`JAZZCASH_INQUIRY_ENDPOINT`, default
//!    `/ApplicationAPI/API/PaymentInquiry/Inquire` on the form's host), verifies the
//!    response hash, and maps `pp_ResponseCode == "000"` plus
//!    `pp_PaymentResponseCode == "000"` to paid (the amount is checked by the API).
//!    **Needs sandbox verification:** the inquiry field set, the response hash recipe,
//!    whether `pp_Amount` is echoed, and the payment response codes (`000` paid,
//!    `124`/`157` pending; other codes are treated as failed).
//!
//! `pp_SecureHash` = uppercase hex HMAC-SHA256, keyed with the integrity salt, over
//! `salt & v1 & v2 & …`: the values of every non-empty field whose name starts with
//! `pp` (so `pp_*` and the `ppmpf_*` pass-through fields), except `pp_SecureHash`,
//! ordered by field name (byte order).
//!
//! References: `pp_TxnRefNo` and `pp_BillReference` allow at most 20 characters, too few
//! for a UUID, so both carry [`txn_ref`] (the first 20 hex digits of the UUIDv7 order
//! id: its millisecond timestamp plus 32 bits) and the full order id travels in the
//! signed pass-through field `ppmpf_1`.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use domain::Paisa;
use domain::calendar::KARACHI;
use hmac::{Hmac, Mac as _};
use reqwest::Client;
use secrecy::{ExposeSecret as _, SecretString};
use serde_json::{Map, Value};
use sha2::Sha256;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::{
    CallbackRequest, CheckoutAction, HttpMethod, Inquiry, Order, Outcome, OutcomeStatus,
    PaymentError, PaymentProvider, ProviderName,
};

type HmacSha256 = Hmac<Sha256>;

/// Default `JAZZCASH_ENDPOINT`: the sandbox Page Redirection form.
pub const SANDBOX_ENDPOINT: &str =
    "https://sandbox.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/";
/// Path of the return URL (relative to `APP_BASE_URL`).
pub const RETURN_PATH: &str = "/api/v1/payments/jazzcash/return";
pub const VERSION: &str = "1.1";
/// Mobile-wallet payment on the hosted page.
pub const TXN_TYPE: &str = "MWALLET";
pub const CURRENCY: &str = "PKR";
pub const SUCCESS_CODE: &str = "000";
/// Pass-through field carrying the full order id.
pub const ORDER_ID_FIELD: &str = "ppmpf_1";
pub const HASH_FIELD: &str = "pp_SecureHash";
/// How long the buyer has to finish paying on JazzCash.
pub const CHECKOUT_VALIDITY: time::Duration = time::Duration::hours(1);
/// Payment response codes the Status Inquiry reports for a payment that is not final
/// yet. **Needs sandbox verification.**
pub const PENDING_CODES: [&str; 2] = ["124", "157"];
/// Default timeout of one Status Inquiry call.
pub const INQUIRY_TIMEOUT: Duration = Duration::from_secs(8);
/// Longest stored failure reason (characters).
const MAX_REASON_CHARS: usize = 300;
/// Longest `pp_Description` (characters).
const MAX_DESCRIPTION_CHARS: usize = 100;

/// Merchant credentials and URLs.
#[derive(Clone)]
pub struct JazzCashConfig {
    pub merchant_id: String,
    pub password: SecretString,
    pub integrity_salt: SecretString,
    /// Page Redirection form URL (sandbox or live).
    pub endpoint: Url,
    /// Status Inquiry API URL (sandbox or live).
    pub inquiry_endpoint: Url,
    /// Timeout of one inquiry call ([`INQUIRY_TIMEOUT`] by default).
    pub inquiry_timeout: Duration,
    /// `{APP_BASE_URL}/api/v1/payments/jazzcash/return`.
    pub return_url: Url,
}

impl fmt::Debug for JazzCashConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JazzCashConfig")
            .field("merchant_id", &self.merchant_id)
            .field("endpoint", &self.endpoint.as_str())
            .field("inquiry_endpoint", &self.inquiry_endpoint.as_str())
            .field("return_url", &self.return_url.as_str())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct JazzCashProvider {
    config: JazzCashConfig,
    http: Client,
}

impl JazzCashProvider {
    /// Fails only if the HTTP client (TLS) can't be built.
    pub fn new(config: JazzCashConfig) -> Result<Self, PaymentError> {
        let http = Client::builder()
            .timeout(config.inquiry_timeout)
            .connect_timeout(config.inquiry_timeout.min(Duration::from_secs(5)))
            // Fixed endpoint: never follow a redirect with the merchant password.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| {
                PaymentError::Transport(format!("could not build the HTTP client: {e}"))
            })?;
        Ok(Self { config, http })
    }

    fn salt(&self) -> &str {
        self.config.integrity_salt.expose_secret()
    }

    /// The signed Status Inquiry request body for `reference`.
    fn inquiry_fields(&self, reference: &str) -> Vec<(String, String)> {
        let mut fields = vec![
            ("pp_MerchantID".to_owned(), self.config.merchant_id.clone()),
            (
                "pp_Password".to_owned(),
                self.config.password.expose_secret().to_owned(),
            ),
            ("pp_TxnRefNo".to_owned(), reference.to_owned()),
        ];
        let hash = secure_hash(self.salt(), &fields);
        fields.push((HASH_FIELD.to_owned(), hash));
        fields
    }

    /// Reads a Status Inquiry response for `order` (see the module docs).
    fn read_inquiry(
        &self,
        order: &Order,
        reference: &str,
        body: &Map<String, Value>,
    ) -> Result<Inquiry, PaymentError> {
        let fields = response_fields(body);
        let response = CallbackRequest { fields };
        let provided = response
            .non_empty(HASH_FIELD)
            .ok_or(PaymentError::InvalidSignature)?;
        if !verify_secure_hash(self.salt(), &response.fields, provided) {
            return Err(PaymentError::InvalidSignature);
        }
        // Everything below is signed by JazzCash.
        if response
            .non_empty("pp_TxnRefNo")
            .is_some_and(|echoed| echoed != reference)
        {
            return Err(PaymentError::Malformed(
                "the inquiry answered for another transaction".into(),
            ));
        }
        if response
            .non_empty("pp_MerchantID")
            .is_some_and(|merchant| merchant != self.config.merchant_id)
        {
            return Err(PaymentError::Malformed(
                "another merchant's transaction".into(),
            ));
        }
        let code = response.non_empty("pp_ResponseCode").unwrap_or_default();
        if code != SUCCESS_CODE {
            // The inquiry itself did not succeed (e.g. an unknown transaction): no answer
            // about the payment yet.
            let message = response
                .non_empty("pp_ResponseMessage")
                .unwrap_or("no message");
            return Ok(Inquiry::Pending {
                detail: truncate_chars(
                    &format!("inquiry code {code}: {message}"),
                    MAX_REASON_CHARS,
                ),
            });
        }
        let payment_code = response
            .non_empty("pp_PaymentResponseCode")
            .ok_or_else(|| PaymentError::Malformed("missing `pp_PaymentResponseCode`".into()))?;
        let message = response
            .non_empty("pp_PaymentResponseMessage")
            .unwrap_or("Payment was not completed");
        if PENDING_CODES.contains(&payment_code) {
            return Ok(Inquiry::Pending {
                detail: truncate_chars(
                    &format!("{message} (code {payment_code})"),
                    MAX_REASON_CHARS,
                ),
            });
        }
        // The charged amount, when echoed; the checkout form's amount is covered by our
        // own hash, so the order amount stands in otherwise.
        let amount = match response.non_empty("pp_Amount") {
            None => order.amount,
            Some(raw) => raw
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| raw.parse::<i64>().ok())
                .flatten()
                .map(Paisa::new)
                .ok_or_else(|| PaymentError::Malformed("invalid `pp_Amount`".into()))?,
        };
        let status = if response
            .non_empty("pp_TxnCurrency")
            .is_some_and(|currency| currency != CURRENCY)
        {
            OutcomeStatus::Failed {
                reason: "JazzCash reported a currency other than PKR.".to_owned(),
            }
        } else if payment_code == SUCCESS_CODE {
            OutcomeStatus::Paid
        } else {
            OutcomeStatus::Failed {
                reason: truncate_chars(
                    &format!("JazzCash: {message} (code {payment_code})"),
                    MAX_REASON_CHARS,
                ),
            }
        };
        Ok(Inquiry::Settled(Outcome {
            order_id: order.id,
            provider_txn_id: format!("jazzcash_{reference}"),
            status,
            amount,
            raw: response.to_json(),
        }))
    }
}

/// A JSON response as form-like fields: strings as they are, numbers and booleans as
/// text, `null` as empty (so it is not hashed); nested values are left out.
fn response_fields(body: &Map<String, Value>) -> Vec<(String, String)> {
    body.iter()
        .filter_map(|(name, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                Value::Null => String::new(),
                Value::Array(_) | Value::Object(_) => return None,
            };
            Some((name.clone(), text))
        })
        .collect()
}

/// `pp_TxnRefNo` / `pp_BillReference` for an order: the first 20 hex digits of its id,
/// uppercase (unique per order; one order is one payment attempt).
pub fn txn_ref(order_id: Uuid) -> String {
    let mut simple = order_id.simple().to_string();
    simple.truncate(20);
    simple.make_ascii_uppercase();
    simple
}

/// `yyyyMMddHHmmss` in Asia/Karachi.
pub fn karachi_timestamp(at: OffsetDateTime) -> String {
    let t = at.to_offset(KARACHI);
    format!(
        "{:04}{:02}{:02}{:02}{:02}{:02}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// Whether a field takes part in `pp_SecureHash`.
fn is_hashed(name: &str) -> bool {
    name.starts_with("pp") && name != HASH_FIELD
}

/// The string that gets signed: `salt&v1&v2…` (see the module docs).
pub fn hash_message(salt: &str, fields: &[(String, String)]) -> String {
    let mut signed: Vec<(&str, &str)> = fields
        .iter()
        .filter(|(name, value)| is_hashed(name) && !value.is_empty())
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    // `str` ordering is byte order, like PHP's `ksort` on these ASCII names.
    signed.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut message = String::from(salt);
    for (_, value) in signed {
        message.push('&');
        message.push_str(value);
    }
    message
}

fn hash_mac(salt: &str, fields: &[(String, String)]) -> HmacSha256 {
    // HMAC takes keys of any length.
    let mut mac = <HmacSha256 as hmac::KeyInit>::new_from_slice(salt.as_bytes())
        .unwrap_or_else(|_| unreachable!("HMAC accepts any key length"));
    mac.update(hash_message(salt, fields).as_bytes());
    mac
}

/// `pp_SecureHash` for `fields` (uppercase hex).
pub fn secure_hash(salt: &str, fields: &[(String, String)]) -> String {
    hex::encode_upper(hash_mac(salt, fields).finalize().into_bytes())
}

/// Constant-time check of a received `pp_SecureHash` (hex, any case).
pub fn verify_secure_hash(salt: &str, fields: &[(String, String)], provided: &str) -> bool {
    let Ok(tag) = hex::decode(provided.trim()) else {
        return false;
    };
    hash_mac(salt, fields).verify_slice(&tag).is_ok()
}

/// ASCII letters, digits and single spaces (JazzCash rejects some punctuation).
fn description(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let mut out = String::from("CollabSeal");
    for word in cleaned.split_whitespace() {
        if out.len() + 1 + word.len() > MAX_DESCRIPTION_CHARS {
            break;
        }
        out.push(' ');
        out.push_str(word);
    }
    out
}

fn truncate_chars(raw: &str, max: usize) -> String {
    raw.chars().take(max).collect()
}

#[async_trait]
impl PaymentProvider for JazzCashProvider {
    fn name(&self) -> ProviderName {
        ProviderName::JazzCash
    }

    async fn checkout(&self, order: &Order) -> Result<CheckoutAction, PaymentError> {
        if order.amount <= Paisa::ZERO {
            return Err(PaymentError::Checkout("amount must be positive".into()));
        }
        let reference = txn_ref(order.id);
        let pairs: [(&str, String); 14] = [
            ("pp_Version", VERSION.to_owned()),
            ("pp_TxnType", TXN_TYPE.to_owned()),
            ("pp_Language", "EN".to_owned()),
            ("pp_MerchantID", self.config.merchant_id.clone()),
            (
                "pp_Password",
                self.config.password.expose_secret().to_owned(),
            ),
            ("pp_TxnRefNo", reference.clone()),
            // Paisa: JazzCash reads the last two digits as decimals.
            ("pp_Amount", order.amount.as_i64().to_string()),
            ("pp_TxnCurrency", CURRENCY.to_owned()),
            ("pp_TxnDateTime", karachi_timestamp(order.created_at)),
            ("pp_BillReference", reference),
            ("pp_Description", description(&order.description)),
            (
                "pp_TxnExpiryDateTime",
                karachi_timestamp(order.created_at + CHECKOUT_VALIDITY),
            ),
            ("pp_ReturnURL", self.config.return_url.to_string()),
            (ORDER_ID_FIELD, order.id.hyphenated().to_string()),
        ];
        let mut fields: Vec<(String, String)> = pairs
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        let hash = secure_hash(self.salt(), &fields);
        fields.push((HASH_FIELD.to_owned(), hash));
        Ok(CheckoutAction {
            method: HttpMethod::Post,
            url: self.config.endpoint.clone(),
            fields: Some(fields),
        })
    }

    async fn verify_callback(&self, request: &CallbackRequest) -> Result<Outcome, PaymentError> {
        let provided = request
            .non_empty(HASH_FIELD)
            .ok_or(PaymentError::InvalidSignature)?;
        if !verify_secure_hash(self.salt(), &request.fields, provided) {
            return Err(PaymentError::InvalidSignature);
        }
        // Checked after the hash, so unsigned junk is reported as unsigned.
        if let Some(field) = request.repeated_field() {
            return Err(PaymentError::Malformed(format!("`{field}` is repeated")));
        }

        // Everything below is signed by JazzCash.
        let order_id = request
            .non_empty(ORDER_ID_FIELD)
            .and_then(|raw| Uuid::parse_str(raw).ok())
            .ok_or_else(|| PaymentError::Malformed(format!("missing `{ORDER_ID_FIELD}`")))?;
        let reference = request
            .non_empty("pp_TxnRefNo")
            .ok_or_else(|| PaymentError::Malformed("missing `pp_TxnRefNo`".into()))?;
        let expected = txn_ref(order_id);
        if reference != expected
            || request
                .non_empty("pp_BillReference")
                .is_some_and(|bill| bill != expected)
        {
            return Err(PaymentError::Malformed(
                "the transaction reference does not belong to the order".into(),
            ));
        }
        if request
            .non_empty("pp_MerchantID")
            .is_some_and(|merchant| merchant != self.config.merchant_id)
        {
            return Err(PaymentError::Malformed("another merchant's payment".into()));
        }
        let amount = request
            .non_empty("pp_Amount")
            .filter(|raw| raw.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|raw| raw.parse::<i64>().ok())
            .map(Paisa::new)
            .ok_or_else(|| PaymentError::Malformed("missing or invalid `pp_Amount`".into()))?;
        let code = request
            .non_empty("pp_ResponseCode")
            .ok_or_else(|| PaymentError::Malformed("missing `pp_ResponseCode`".into()))?;

        let status = if request.non_empty("pp_TxnCurrency") != Some(CURRENCY) {
            OutcomeStatus::Failed {
                reason: "JazzCash reported a currency other than PKR.".to_owned(),
            }
        } else if code == SUCCESS_CODE {
            OutcomeStatus::Paid
        } else {
            let message = request
                .non_empty("pp_ResponseMessage")
                .unwrap_or("Payment was not completed");
            OutcomeStatus::Failed {
                reason: truncate_chars(
                    &format!("JazzCash: {message} (code {code})"),
                    MAX_REASON_CHARS,
                ),
            }
        };
        Ok(Outcome {
            order_id,
            provider_txn_id: format!("jazzcash_{reference}"),
            status,
            amount,
            raw: request.to_json(),
        })
    }

    async fn inquire(&self, order: &Order) -> Result<Inquiry, PaymentError> {
        let reference = txn_ref(order.id);
        let body: Map<String, Value> = self
            .inquiry_fields(&reference)
            .into_iter()
            .map(|(name, value)| (name, Value::String(value)))
            .collect();
        let response = self
            .http
            .post(self.config.inquiry_endpoint.clone())
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                PaymentError::Transport(format!("status inquiry failed: {}", e.without_url()))
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(PaymentError::Transport(format!(
                "status inquiry answered HTTP {}",
                status.as_u16()
            )));
        }
        let answer: Value = response.json().await.map_err(|e| {
            PaymentError::Transport(format!(
                "status inquiry body unreadable: {}",
                e.without_url()
            ))
        })?;
        let Value::Object(answer) = answer else {
            return Err(PaymentError::Malformed(
                "the inquiry answer is not a JSON object".into(),
            ));
        };
        self.read_inquiry(order, &reference, &answer)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const SALT: &str = "8x0z9uw2s1";

    fn provider() -> JazzCashProvider {
        provider_at("https://sandbox.jazzcash.com.pk/ApplicationAPI/API/PaymentInquiry/Inquire")
    }

    fn provider_at(inquiry: &str) -> JazzCashProvider {
        JazzCashProvider::new(JazzCashConfig {
            merchant_id: "MC12345".into(),
            password: SecretString::from("pa55word"),
            integrity_salt: SecretString::from(SALT),
            endpoint: Url::parse(SANDBOX_ENDPOINT).unwrap(),
            inquiry_endpoint: Url::parse(inquiry).unwrap(),
            inquiry_timeout: Duration::from_millis(300),
            return_url: Url::parse("http://localhost:3000/api/v1/payments/jazzcash/return")
                .unwrap(),
        })
        .unwrap()
    }

    fn order() -> Order {
        Order {
            id: Uuid::parse_str("019ad000-0000-7000-8000-000000000001").unwrap(),
            amount: Paisa::new(49_900),
            description: "5 Sparks".into(),
            created_at: datetime!(2026-12-02 10:00:00 UTC),
        }
    }

    fn field<'a>(fields: &'a [(String, String)], name: &str) -> &'a str {
        fields
            .iter()
            .find(|(k, _)| k == name)
            .map_or_else(|| panic!("no {name}"), |(_, v)| v.as_str())
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// A return payload as JazzCash would post it, signed with `SALT`.
    fn signed_return(overrides: &[(&str, &str)]) -> CallbackRequest {
        let mut fields = pairs(&[
            ("pp_Amount", "49900"),
            ("pp_AuthCode", ""),
            ("pp_BankID", ""),
            ("pp_BillReference", "019AD000000070008000"),
            ("pp_Language", "EN"),
            ("pp_MerchantID", "MC12345"),
            ("pp_ResponseCode", "000"),
            (
                "pp_ResponseMessage",
                "Thank you for Using JazzCash, your transaction was successful.",
            ),
            ("pp_RetreivalReferenceNo", "201202150512"),
            ("pp_SubMerchantId", ""),
            ("pp_TxnCurrency", "PKR"),
            ("pp_TxnDateTime", "20261202150000"),
            ("pp_TxnRefNo", "019AD000000070008000"),
            ("pp_TxnType", "MWALLET"),
            ("pp_Version", "1.1"),
            ("ppmpf_1", "019ad000-0000-7000-8000-000000000001"),
            ("ppmpf_2", ""),
        ]);
        for (name, value) in overrides {
            if let Some(slot) = fields.iter_mut().find(|(k, _)| k == name) {
                slot.1 = (*value).to_owned();
            } else {
                fields.push(((*name).to_owned(), (*value).to_owned()));
            }
        }
        let hash = secure_hash(SALT, &fields);
        fields.push((HASH_FIELD.to_owned(), hash));
        CallbackRequest { fields }
    }

    #[test]
    fn references_and_timestamps() {
        assert_eq!(txn_ref(order().id), "019AD000000070008000");
        assert_eq!(txn_ref(Uuid::now_v7()).len(), 20);
        // Karachi is UTC+5.
        assert_eq!(
            karachi_timestamp(datetime!(2026-12-31 19:30:05 UTC)),
            "20270101003005"
        );
        assert_eq!(
            description("Brand Pass (30 days)"),
            "CollabSeal Brand Pass 30 days"
        );
        assert!(description(&"word ".repeat(100)).len() <= MAX_DESCRIPTION_CHARS);
    }

    #[test]
    fn hash_message_sorts_non_empty_pp_fields() {
        let fields = pairs(&[
            ("pp_TxnRefNo", "T1"),
            ("ppmpf_1", "x"),
            ("pp_Amount", "100"),
            ("pp_BankID", ""),
            ("pp_SecureHash", "IGNORED"),
            ("other", "ignored"),
            ("pp_Version", "1.1"),
        ]);
        assert_eq!(hash_message("salt", &fields), "salt&100&T1&1.1&x");
    }

    /// Fixed vector. The expected value was computed independently (Python `hmac`,
    /// SHA-256, key = salt) over the sorted values.
    #[tokio::test]
    async fn checkout_form_matches_the_hash_vector() {
        let action = provider().checkout(&order()).await.unwrap();
        assert_eq!(action.method, HttpMethod::Post);
        assert_eq!(action.url.as_str(), SANDBOX_ENDPOINT);
        let fields = action.fields.unwrap();
        assert_eq!(field(&fields, "pp_Version"), "1.1");
        assert_eq!(field(&fields, "pp_TxnType"), "MWALLET");
        assert_eq!(field(&fields, "pp_Amount"), "49900");
        assert_eq!(field(&fields, "pp_TxnCurrency"), "PKR");
        assert_eq!(field(&fields, "pp_TxnRefNo"), "019AD000000070008000");
        assert_eq!(field(&fields, "pp_BillReference"), "019AD000000070008000");
        assert_eq!(field(&fields, "pp_TxnDateTime"), "20261202150000");
        assert_eq!(field(&fields, "pp_TxnExpiryDateTime"), "20261202160000");
        assert_eq!(field(&fields, "pp_Description"), "CollabSeal 5 Sparks");
        assert_eq!(
            field(&fields, "ppmpf_1"),
            "019ad000-0000-7000-8000-000000000001"
        );
        assert_eq!(
            hash_message(SALT, &fields),
            "8x0z9uw2s1&49900&019AD000000070008000&CollabSeal 5 Sparks&EN&MC12345&pa55word\
             &http://localhost:3000/api/v1/payments/jazzcash/return&PKR&20261202150000\
             &20261202160000&019AD000000070008000&MWALLET&1.1&019ad000-0000-7000-8000-000000000001"
        );
        assert_eq!(
            field(&fields, HASH_FIELD),
            "D2F858843DA0FA936FCA82FC5E7A162E80338CA2DC5F8D98E80D37014CC1FBDB"
        );
        assert!(verify_secure_hash(
            SALT,
            &fields,
            field(&fields, HASH_FIELD)
        ));
        assert!(!format!("{:?}", provider()).contains("pa55word"));
        assert!(!format!("{:?}", provider()).contains(SALT));
    }

    #[tokio::test]
    async fn a_successful_return_is_paid() {
        let outcome = provider()
            .verify_callback(&signed_return(&[]))
            .await
            .unwrap();
        assert_eq!(outcome.order_id, order().id);
        assert_eq!(outcome.status, OutcomeStatus::Paid);
        assert_eq!(outcome.amount, Paisa::new(49_900));
        assert_eq!(outcome.provider_txn_id, "jazzcash_019AD000000070008000");
        assert_eq!(outcome.raw["pp_ResponseCode"], "000");
        // Lowercase hex is accepted too.
        let mut lower = signed_return(&[]);
        let last = lower.fields.last_mut().unwrap();
        last.1 = last.1.to_lowercase();
        assert!(provider().verify_callback(&lower).await.is_ok());
    }

    #[tokio::test]
    async fn tampered_returns_are_rejected() {
        // Change a signed value after signing.
        let mut tampered = signed_return(&[]);
        tampered
            .fields
            .iter_mut()
            .find(|(k, _)| k == "pp_Amount")
            .unwrap()
            .1 = "4990000".into();
        assert!(matches!(
            provider().verify_callback(&tampered).await,
            Err(PaymentError::InvalidSignature)
        ));
        // Add a signed field after signing.
        let mut added = signed_return(&[]);
        added.fields.push(("ppmpf_3".into(), "extra".into()));
        assert!(matches!(
            provider().verify_callback(&added).await,
            Err(PaymentError::InvalidSignature)
        ));
        // Missing or garbage hash.
        let mut missing = signed_return(&[]);
        missing.fields.pop();
        let mut garbage = signed_return(&[]);
        garbage.fields.last_mut().unwrap().1 = "not hex".into();
        for request in [missing, garbage] {
            assert!(matches!(
                provider().verify_callback(&request).await,
                Err(PaymentError::InvalidSignature)
            ));
        }
        // A repeated field without a valid hash is plain unsigned junk.
        let mut repeated = signed_return(&[]);
        repeated.fields.insert(0, ("pp_Amount".into(), "1".into()));
        assert!(matches!(
            provider().verify_callback(&repeated).await,
            Err(PaymentError::InvalidSignature)
        ));
        // Signed with another salt.
        let mut other_salt = signed_return(&[]);
        other_salt.fields.pop();
        let hash = secure_hash("another-salt", &other_salt.fields);
        other_salt.fields.push((HASH_FIELD.into(), hash));
        assert!(matches!(
            provider().verify_callback(&other_salt).await,
            Err(PaymentError::InvalidSignature)
        ));
    }

    #[tokio::test]
    async fn signed_but_inconsistent_returns_are_malformed() {
        for overrides in [
            vec![("ppmpf_1", "")],
            vec![("ppmpf_1", "not-a-uuid")],
            vec![("pp_TxnRefNo", "T20261202150000")],
            vec![("pp_BillReference", "SOMETHINGELSE")],
            vec![("pp_MerchantID", "MC99999")],
            vec![("pp_Amount", "499.00")],
            vec![("pp_ResponseCode", "")],
        ] {
            assert!(
                matches!(
                    provider().verify_callback(&signed_return(&overrides)).await,
                    Err(PaymentError::Malformed(_))
                ),
                "{overrides:?}"
            );
        }
    }

    #[tokio::test]
    async fn declines_and_wrong_currency_fail() {
        let declined = provider()
            .verify_callback(&signed_return(&[
                ("pp_ResponseCode", "124"),
                (
                    "pp_ResponseMessage",
                    "Order is placed and waiting for financials to be received over the counter.",
                ),
            ]))
            .await
            .unwrap();
        let OutcomeStatus::Failed { reason } = declined.status else {
            panic!("not failed");
        };
        assert!(reason.starts_with("JazzCash: Order is placed"), "{reason}");
        assert!(reason.ends_with("(code 124)"), "{reason}");

        let usd = provider()
            .verify_callback(&signed_return(&[("pp_TxnCurrency", "USD")]))
            .await
            .unwrap();
        assert!(matches!(usd.status, OutcomeStatus::Failed { .. }));
    }

    // ------------------------------------------------------------ status inquiry

    /// A Status Inquiry answer signed with `SALT` (after `overrides`), as JSON.
    fn signed_inquiry(overrides: &[(&str, &str)]) -> Value {
        let mut fields = pairs(&[
            ("pp_ResponseCode", "000"),
            ("pp_ResponseMessage", "Operation completed successfully."),
            ("pp_Status", "Completed"),
            ("pp_PaymentResponseCode", "000"),
            (
                "pp_PaymentResponseMessage",
                "Thank you for Using JazzCash, your transaction was successful.",
            ),
            ("pp_TxnRefNo", "019AD000000070008000"),
            ("pp_MerchantID", "MC12345"),
            ("pp_Amount", "49900"),
            ("pp_RetreivalReferenceNo", "201202150512"),
            ("pp_AuthCode", ""),
        ]);
        for (name, value) in overrides {
            if let Some(slot) = fields.iter_mut().find(|(k, _)| k == name) {
                slot.1 = (*value).to_owned();
            } else {
                fields.push(((*name).to_owned(), (*value).to_owned()));
            }
        }
        let hash = secure_hash(SALT, &fields);
        fields.push((HASH_FIELD.to_owned(), hash));
        let mut object: Map<String, Value> = fields
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        // JazzCash sends some empty values as null; they are not hashed.
        object.insert("pp_SettlementExpiry".into(), Value::Null);
        Value::Object(object)
    }

    async fn inquiry_server(response: wiremock::ResponseTemplate) -> wiremock::MockServer {
        use wiremock::matchers::{header, method, path};
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(method("POST"))
            .and(path("/ApplicationAPI/API/PaymentInquiry/Inquire"))
            .and(header("content-type", "application/json"))
            .respond_with(response)
            .mount(&server)
            .await;
        server
    }

    async fn inquire_with(
        response: wiremock::ResponseTemplate,
    ) -> (Result<Inquiry, PaymentError>, wiremock::MockServer) {
        let server = inquiry_server(response).await;
        let url = format!("{}/ApplicationAPI/API/PaymentInquiry/Inquire", server.uri());
        let result = provider_at(&url).inquire(&order()).await;
        (result, server)
    }

    #[tokio::test]
    async fn a_confirmed_inquiry_is_paid_and_the_request_is_signed() {
        let (result, server) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_json(signed_inquiry(&[])))
                .await;
        let Ok(Inquiry::Settled(outcome)) = result else {
            panic!("not settled: {result:?}");
        };
        assert_eq!(outcome.status, OutcomeStatus::Paid);
        assert_eq!(outcome.order_id, order().id);
        assert_eq!(outcome.amount, Paisa::new(49_900));
        assert_eq!(outcome.provider_txn_id, "jazzcash_019AD000000070008000");

        // What we sent: the reference, merchant and password, signed with the same recipe.
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        let sent: Map<String, Value> = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(sent["pp_TxnRefNo"], "019AD000000070008000");
        assert_eq!(sent["pp_MerchantID"], "MC12345");
        assert_eq!(sent["pp_Password"], "pa55word");
        let unsigned: Vec<(String, String)> = sent
            .iter()
            .filter(|(k, _)| *k != HASH_FIELD)
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(
            hash_message(SALT, &unsigned),
            "8x0z9uw2s1&MC12345&pa55word&019AD000000070008000"
        );
        assert!(verify_secure_hash(
            SALT,
            &unsigned,
            sent[HASH_FIELD].as_str().unwrap()
        ));

        // Without `pp_Amount` the order amount stands in (bound by our checkout hash).
        let mut no_amount = signed_inquiry(&[]);
        let object = no_amount.as_object_mut().unwrap();
        object.remove("pp_Amount");
        object.remove(HASH_FIELD);
        let fields = response_fields(object);
        object.insert(HASH_FIELD.into(), Value::String(secure_hash(SALT, &fields)));
        let (result, _) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_json(no_amount)).await;
        assert!(matches!(
            result,
            Ok(Inquiry::Settled(Outcome { status: OutcomeStatus::Paid, amount, .. })) if amount == Paisa::new(49_900)
        ));
    }

    #[tokio::test]
    async fn a_declined_inquiry_fails_and_pending_codes_stay_pending() {
        let declined = signed_inquiry(&[
            ("pp_PaymentResponseCode", "199"),
            ("pp_PaymentResponseMessage", "Transaction was declined."),
        ]);
        let (result, _) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_json(declined)).await;
        let Ok(Inquiry::Settled(Outcome {
            status: OutcomeStatus::Failed { reason },
            ..
        })) = result
        else {
            panic!("not failed: {result:?}");
        };
        assert!(
            reason.contains("declined") && reason.ends_with("(code 199)"),
            "{reason}"
        );

        for overrides in [
            vec![("pp_PaymentResponseCode", "157")],
            vec![("pp_PaymentResponseCode", "124")],
            // The inquiry itself did not succeed (unknown transaction): no answer yet.
            vec![("pp_ResponseCode", "110"), ("pp_PaymentResponseCode", "")],
        ] {
            let (result, _) = inquire_with(
                wiremock::ResponseTemplate::new(200).set_body_json(signed_inquiry(&overrides)),
            )
            .await;
            assert!(
                matches!(result, Ok(Inquiry::Pending { .. })),
                "{overrides:?}: {result:?}"
            );
        }

        // A paid answer for another amount is reported as such (the API refuses it).
        let (result, _) = inquire_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(signed_inquiry(&[("pp_Amount", "100")])),
        )
        .await;
        assert!(matches!(
            result,
            Ok(Inquiry::Settled(Outcome { amount, .. })) if amount == Paisa::new(100)
        ));
    }

    #[tokio::test]
    async fn a_tampered_or_foreign_inquiry_answer_is_refused() {
        // Flip the payment code after signing.
        let mut tampered = signed_inquiry(&[("pp_PaymentResponseCode", "199")]);
        tampered["pp_PaymentResponseCode"] = Value::String("000".into());
        let (result, _) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_json(tampered)).await;
        assert!(
            matches!(result, Err(PaymentError::InvalidSignature)),
            "{result:?}"
        );

        // No hash at all.
        let mut unsigned = signed_inquiry(&[]);
        unsigned.as_object_mut().unwrap().remove(HASH_FIELD);
        let (result, _) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_json(unsigned)).await;
        assert!(matches!(result, Err(PaymentError::InvalidSignature)));

        // Correctly signed, but about another transaction or merchant.
        for overrides in [
            [("pp_TxnRefNo", "019AD000000070009999")],
            [("pp_MerchantID", "MC99999")],
        ] {
            let (result, _) = inquire_with(
                wiremock::ResponseTemplate::new(200).set_body_json(signed_inquiry(&overrides)),
            )
            .await;
            assert!(
                matches!(result, Err(PaymentError::Malformed(_))),
                "{result:?}"
            );
        }
    }

    #[tokio::test]
    async fn inquiry_transport_problems_are_not_answers() {
        // Slower than the client timeout.
        let slow = wiremock::ResponseTemplate::new(200)
            .set_body_json(signed_inquiry(&[]))
            .set_delay(Duration::from_secs(2));
        let started = std::time::Instant::now();
        let (result, _) = inquire_with(slow).await;
        assert!(
            matches!(result, Err(PaymentError::Transport(_))),
            "{result:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(2));

        let (result, _) = inquire_with(wiremock::ResponseTemplate::new(503)).await;
        assert!(
            matches!(result, Err(PaymentError::Transport(_))),
            "{result:?}"
        );
        let (result, _) =
            inquire_with(wiremock::ResponseTemplate::new(200).set_body_string("<html>")).await;
        assert!(
            matches!(result, Err(PaymentError::Transport(_))),
            "{result:?}"
        );
        // A redirect is never followed (the request carries the merchant password).
        let (result, _) = inquire_with(
            wiremock::ResponseTemplate::new(302).insert_header("location", "https://evil.example/"),
        )
        .await;
        assert!(
            matches!(result, Err(PaymentError::Transport(_))),
            "{result:?}"
        );

        // Nothing listening; the error never carries the password.
        let result = provider_at("http://127.0.0.1:1/inquire")
            .inquire(&order())
            .await;
        let Err(PaymentError::Transport(message)) = result else {
            panic!("{result:?}");
        };
        assert!(!message.contains("pa55word"), "{message}");
    }
}
