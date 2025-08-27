use rand::Rng;
use once_cell::sync::Lazy;
use std::collections::HashMap;


static ALPHANUMERIC: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
static PREFIXES: Lazy<HashMap<&str, &str>> = Lazy::new(|| {
    let mut m = HashMap::new();
    m.insert("campaign", "cmp");
    m.insert("contact", "cnt");
    m.insert("template", "tpl");
    m.insert("user", "usr");
    m.insert("org", "org");
    m.insert("job", "job");
    m
});

pub fn generate_id(prefix: &str) -> String {
    let mut rng = rand::thread_rng();
    let prefix = PREFIXES.get(prefix).unwrap_or(&prefix);

    let mut id = String::with_capacity(prefix.len() + 22);
    id.push_str(prefix);

    for _ in 0..22 {
        let idx = rng.gen_range(0..ALPHANUMERIC.len());
        id.push(ALPHANUMERIC[idx] as char);
    }

    id
}

pub fn generate_token() -> String {
    generate_id("token")
}

pub fn generate_campaign_id() -> String {
    generate_id("campaign")
}

pub fn generate_contact_id() -> String {
    generate_id("contact")
}

pub fn generate_template_id() -> String {
    generate_id("template")
}

pub fn generate_user_id() -> String {
    generate_id("user")
}

pub fn generate_org_id() -> String {
    generate_id("org")
}

pub fn generate_job_id() -> String {
    generate_id("job")
}

pub fn hash_password(password: &str) -> Result<String, bcrypt::BcryptError> {
    bcrypt::hash(password, bcrypt::DEFAULT_COST)
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, bcrypt::BcryptError> {
    bcrypt::verify(password, hash)
}

pub fn generate_unsubscribe_token(contact_id: uuid::Uuid, campaign_id: uuid::Uuid) -> String {
    use sha2::{Sha256, Digest};
    let mut hasher = Sha256::new();
    hasher.update(format!("{}_{}", contact_id, campaign_id));
    format!("{:x}", hasher.finalize())
}

pub fn validate_unsubscribe_token(token: &str, contact_id: uuid::Uuid, campaign_id: uuid::Uuid) -> bool {
    let expected_token = generate_unsubscribe_token(contact_id, campaign_id);
    token == expected_token
}
