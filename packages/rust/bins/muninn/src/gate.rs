//! Who is calling, in the words of Gate.
//!
//! Gate is the only way out of an agent's sandbox. It removes whatever an
//! agent claims about itself and adds one `Gate-Caller` header to every
//! request: base64url JSON that names the run, the agent, everyone who can
//! read its replies and what its model may read.

use std::collections::BTreeSet;

use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use hyper::HeaderMap;
use muninn_agent::{Memory, Server};
use muninn_store::Visit;
use muninn_vocab::Level;
use serde::Deserialize;

/// The header that Gate adds.
const HEADER: &str = "gate-caller";
const VERSION: u32 = 1;
const LONGEST_NAME: usize = 64;
const LONGEST_INSTANCE: usize = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Caller {
    version: u32,
    /// One run of an agent. Gate never uses the name again.
    instance: String,
    agent: String,
    people: BTreeSet<String>,
    clearance: Option<String>,
}

/// What the caller of one request may do, or why it is refused.
pub(crate) fn admit(headers: &HeaderMap, memory: Memory) -> Result<Server, String> {
    let caller = read(headers)?;
    let agent = format!("a_{}", caller.agent);
    // The prefix is ours, so Gate can never name an agent as a person.
    let mut people: BTreeSet<_> = caller.people.iter().map(|p| format!("p_{p}")).collect();
    people.insert(agent.clone());
    let known = memory.home.people().map_err(|error| error.to_string())?;
    if let Some(id) = people
        .iter()
        .find(|id| !known.iter().any(|person| person.id == **id))
    {
        return Err(format!("`{id}` is not registered with Muninn"));
    }
    let clearance = match caller.clearance.as_deref() {
        None => Level::Open,
        Some(word) => Level::parse(word).ok_or("unknown clearance")?,
    };
    let visit = Visit {
        session: format!("gate {}", caller.instance),
        people,
        clearance,
    };
    Ok(Server {
        memory,
        visit,
        agent,
        // A sandbox may hold more than the program that Gate thinks it is.
        vouched: false,
        sandboxed: true,
    })
}

fn read(headers: &HeaderMap) -> Result<Caller, String> {
    let mut values = headers.get_all(HEADER).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return Err("there should be exactly one Gate-Caller header".to_owned());
    };
    let config =
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
    let json = GeneralPurpose::new(&URL_SAFE, config).decode(value.as_bytes());
    let json = json.map_err(|_| "Gate-Caller is not base64url")?;
    let caller: Caller =
        serde_json::from_slice(&json).map_err(|error| format!("Gate-Caller: {error}"))?;
    if caller.version != VERSION {
        return Err("this version of Gate-Caller is not supported".to_owned());
    }
    let mut people = caller.people.iter();
    let named = is_name(&caller.instance, LONGEST_INSTANCE)
        && is_name(&caller.agent, LONGEST_NAME)
        && people.all(|name| is_name(name, LONGEST_NAME));
    if !named {
        return Err("Gate-Caller has a name with other characters than a-z, 0-9 and -".to_owned());
    }
    Ok(caller)
}

fn is_name(text: &str, longest: usize) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    text.len() <= longest && text.starts_with(plain) && text.chars().all(|c| plain(c) || c == '-')
}
