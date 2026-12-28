//! Finding a place in a friend's room, before there is a village.
//!
//! Everybody in a room lives on the same land, so whoever joins has to know first where the others are. This runs on
//! the thread that opens the village: it goes into the room, hears who lives where, says which site it would like and
//! waits a moment. When two people choose the same site at the same time, the one with the smaller id keeps it.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use crate::{
    net::{self, Invite, Link, Notice, PROTOCOL, Request},
    peers::{Hello, Message, seat},
};

/// What the loading screen says meanwhile.
pub(crate) type Progress = Arc<Mutex<Option<&'static str>>>;

/// How long each step may take.
#[derive(Clone, Copy)]
pub(crate) struct Patience {
    /// Until somebody answers. The way through a relay takes some seconds.
    pub meet: Duration,
    /// From the first answer, for the others to answer too.
    pub hear: Duration,
    /// From naming a site, for others to object.
    pub claim: Duration,
}

pub(crate) const PATIENCE: Patience =
    Patience { meet: Duration::from_secs(45), hear: Duration::from_secs(1), claim: Duration::from_millis(1600) };

const SAY_EVERY: Duration = Duration::from_millis(700);

/// A room that was entered, with a place found in it.
pub(crate) struct Lobby {
    pub link: Link,
    pub online: Option<(String, Option<bool>)>,
    pub room: String,
    pub invites: Vec<Invite>,
    /// Our own invite, for the others to come back to us and to ask more friends. The network says it once.
    pub own: Option<String>,
    pub site: (i32, i32),
}

/// The village sites of a land, as villages are founded on them.
pub(crate) fn sites(seed: u64) -> Vec<(i32, i32)> {
    let round = |value: f32| (f64::from(value) + 0.5).floor() as i32;
    let sites = game_core::village_sites(seed);
    sites.chunks_exact(2).map(|site| (round(site[0]), round(site[1]))).collect()
}

/// The fingerprint of the rules on the land of `seed`: only the same game can meet. It is kept, because working it
/// out founds a village and plays 600 ticks of it.
pub(crate) fn rules(seed: u64) -> String {
    static KNOWN: Mutex<Option<(u64, String)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match &*known {
        Some((of, rules)) if *of == seed => rules.clone(),
        _ => known.insert((seed, game_core::rules_fingerprint(seed))).1.clone(),
    }
}

/// Goes into the room of `invite` and finds a free site there. `me` is our own id, and `name` what we are called.
pub(crate) fn enter(
    link: Link,
    me: &str,
    name: &str,
    invite: Invite,
    seed: u64,
    patience: Patience,
    progress: &Progress,
) -> Result<Lobby, String> {
    let tell = |text| {
        if let Ok(mut progress) = progress.lock() {
            *progress = Some(text);
        }
    };
    tell("Looking for your friends");
    // (the friends are called while the rest is worked out)
    let started = Instant::now();
    link.send(Request::Join { world: invite.world.clone(), invites: vec![invite.clone()] });
    let (sites, rules) = (sites(seed), rules(seed));
    let (mut online, mut own) = (None, None);
    let mut trouble = None;
    let mut heard: BTreeMap<String, Hello> = BTreeMap::new();
    let (mut met, mut said) = (None, None::<Instant>);
    let mut claim: Option<((i32, i32), Instant)> = None;
    loop {
        for notice in link.drain() {
            match notice {
                Notice::Online { id, relayed } => online = Some((id, relayed)),
                Notice::Error(error) => {
                    bevy::log::warn!("Network: {error}");
                    if trouble.as_deref() != Some(crate::net::CLOCKS) {
                        trouble = Some(error);
                    }
                }
                Notice::Neighbour { up: true, .. } => said = None,
                Notice::Invite(code) => own = Some(code),
                Notice::Message { from, body } => {
                    if (heard.len() < crate::together::CROWD || heard.contains_key(&from))
                        && let Ok(Message::Hello(hello)) = serde_json::from_slice(&body)
                    {
                        // (somebody else on the way in has to know at once which site we chose)
                        if hello.arriving && !heard.contains_key(&from) {
                            said = None;
                        }
                        heard.insert(from, *hello);
                    }
                }
                _ => {}
            }
        }
        let same = |hello: &Hello| hello.v == PROTOCOL && hello.rules == rules && hello.seed == seed;
        let members = || heard.values().filter(|hello| !hello.arriving);
        if members().any(|hello| !same(hello)) && !members().any(same) {
            return Err("Your friend plays another version of the game. Update both games and try again.".into());
        }
        if met.is_none() && members().any(same) {
            met = Some(Instant::now());
            tell("Finding a place for your village");
        }
        if met.is_none() && started.elapsed() > patience.meet {
            return Err(match (&online, trouble) {
                (_, Some(error)) if error == crate::net::CLOCKS => error,
                (None, Some(error)) => format!("The network could not be reached. {error}"),
                (Some((_, Some(false))), _) => "Nobody answered, and no relay could be reached. Check your internet connection and firewall, and try again.".into(),
                _ => "Nobody answered. Your friend must be in the room while you join: ask them to open it, to update their game, and to send a new invite.".into(),
            });
        }
        if met.is_some_and(|met: Instant| met.elapsed() >= patience.hear) {
            // Whoever lives here, also those who are away now, and whoever arrives too. When two chose the same site at
            // the same time, the smaller id goes first; a site that was already chosen is left alone.
            let taken = |all: bool| -> Vec<(i32, i32)> {
                let before = |id: &str| id != me && (all || id < me);
                let there = heard.iter().filter(|(id, hello)| !hello.arriving || before(id));
                let there = there.flat_map(|(_, hello)| hello.site.iter().chain(&hello.taken)).copied();
                let claimed = heard.values().flat_map(|hello| &hello.claimed);
                let claimed = claimed.filter(|(id, _)| before(id) && !heard.contains_key(id)).map(|(_, site)| *site);
                there.chain(claimed).collect()
            };
            match claim {
                Some((site, since)) if seat(&[site], &taken(false)).is_some() => {
                    if since.elapsed() >= patience.claim {
                        let mut invites = vec![invite.clone()];
                        let known = heard.iter().filter(|(_, hello)| same(hello));
                        invites.extend(
                            known.filter_map(|(from, hello)| Invite::from_member(&hello.invite, from, &invite.world)).take(23),
                        );
                        return Ok(Lobby { link, online, room: invite.world, invites, own, site });
                    }
                }
                _ => {
                    let site = seat(&sites, &taken(true)).ok_or("There is no place left for another village in this room.")?;
                    claim = Some((site, Instant::now()));
                    said = None;
                }
            }
        }
        if said.is_none_or(|said| said.elapsed() >= SAY_EVERY) {
            said = Some(Instant::now());
            let hello = Hello {
                v: PROTOCOL,
                name: name.into(),
                seed,
                rules: rules.clone(),
                site: claim.map(|(site, _)| site),
                arriving: true,
                ..Default::default()
            };
            if let Ok(body) = serde_json::to_vec(&Message::Hello(Box::new(hello))) {
                link.send(Request::Broadcast(body));
            }
        }
        thread::sleep(Duration::from_millis(40));
    }
}

/// The network of this player when it was started before anybody asked for it.
static EARLY: Mutex<Option<Link>> = Mutex::new(None);

/// Starts the network while the player still looks at the page for playing together: finding a relay and asking the
/// router for a port takes a few seconds, and then that is done.
pub(crate) fn warm_up() {
    if cfg!(test) {
        return;
    }
    if let Ok(mut early) = EARLY.lock()
        && early.is_none()
    {
        *early = Some(open_link());
        thread::spawn(|| rules(crate::DEFAULT_SEED));
    }
}

/// Lets go of that when the player goes to a village of their own.
pub(crate) fn cool_down() {
    if let Ok(mut early) = EARLY.lock() {
        *early = None;
    }
}

/// The network of this player. There is only ever one: two with the same key would take each other's messages.
pub(crate) fn link() -> Link {
    EARLY.lock().ok().and_then(|mut early| early.take()).unwrap_or_else(open_link)
}

/// FLANDERS_LAN=1 keeps the game off the internet: local network only.
fn open_link() -> Link {
    let relays =
        if std::env::var_os("FLANDERS_LAN").is_some() { net::Relays::None } else { net::Relays::Public };
    net::start(net::load_key(), relays)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    const QUICK: Patience = Patience {
        meet: Duration::from_secs(20),
        hear: Duration::from_millis(500),
        claim: Duration::from_millis(1500),
    };

    /// Somebody who lives in the room and says so, until `stop`.
    fn member(home: (i32, i32), away: Vec<(i32, i32)>, rules: String) -> (Invite, mpsc::Sender<()>) {
        member_who_says(home, Hello { taken: away, ..Hello::default() }, rules)
    }

    fn member_who_says(home: (i32, i32), says: Hello, rules: String) -> (Invite, mpsc::Sender<()>) {
        let link = net::start(SecretKey::generate(), net::Relays::None);
        let world = "1337-0011aabb".to_string();
        link.send(Request::Join { world, invites: Vec::new() });
        let invite = loop {
            if let Some(code) = link.drain().into_iter().find_map(|notice| match notice {
                Notice::Invite(code) => Some(code),
                _ => None,
            }) {
                break Invite::decode(&code).unwrap();
            }
            thread::sleep(Duration::from_millis(20));
        };
        let (stop, stopped) = mpsc::channel::<()>();
        thread::spawn(move || {
            while matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                let hello = Hello {
                    v: PROTOCOL,
                    seed: 1337,
                    rules: rules.clone(),
                    life: 1,
                    site: Some(home),
                    ..says.clone()
                };
                let body = serde_json::to_vec(&Message::Hello(Box::new(hello))).unwrap();
                link.send(Request::Broadcast(body));
                thread::sleep(Duration::from_millis(150));
            }
        });
        (invite, stop)
    }

    use std::sync::mpsc;

    fn arrive(invite: Invite) -> thread::JoinHandle<Result<(i32, i32), String>> {
        thread::spawn(move || {
            let key = SecretKey::generate();
            let me = key.public().to_string();
            let link = net::start(key, net::Relays::None);
            enter(link, &me, "Guest", invite, 1337, QUICK, &Progress::default()).map(|lobby| {
                // (stays a moment, so that the other one can still hear it)
                thread::sleep(Duration::from_secs(2));
                // The network says our own invite once, and we need it to be found again: it was kept, or it
                // comes after a quick arrival, and then the game hears it.
                let later = || {
                    (0..100).find_map(|_| {
                        thread::sleep(Duration::from_millis(50));
                        lobby.link.drain().into_iter().find_map(|notice| match notice {
                            Notice::Invite(code) => Some(code),
                            _ => None,
                        })
                    })
                };
                let own = Invite::decode(&lobby.own.clone().or_else(later).expect("our own invite")).unwrap();
                assert_eq!(own.addr.id.to_string(), me);
                assert!(lobby.invites.iter().any(|other| other.addr.id != own.addr.id));
                lobby.site
            })
        })
    }

    #[test]
    fn two_who_arrive_together_get_places_of_their_own() {
        let sites = sites(1337);
        let home = seat(&sites, &[(0, 0)]).unwrap();
        let away = seat(&sites, &[home]).unwrap();
        let (invite, stop) = member(home, vec![away], rules(1337));
        let guests = [arrive(invite.clone()), arrive(invite)];
        let mut taken = vec![home, away];
        for guest in guests {
            let site = guest.join().unwrap().unwrap();
            assert!(sites.contains(&site));
            assert!(seat(&[site], &taken).is_some(), "{site:?} is too near to one of {taken:?}");
            taken.push(site);
        }
        drop(stop);
    }

    /// Somebody chose a site a moment ago, and is silent while their village is founded: the host tells it.
    #[test]
    fn nobody_takes_the_site_of_one_who_is_still_on_the_way() {
        let sites = sites(1337);
        let home = seat(&sites, &[(0, 0)]).unwrap();
        let first = seat(&sites, &[home]).unwrap();
        let hello = Hello { claimed: vec![("zz".into(), first)], ..Hello::default() };
        let (invite, stop) = member_who_says(home, hello, rules(1337));
        let site = arrive(invite).join().unwrap().unwrap();
        assert!(seat(&[site], &[home, first]).is_some(), "{site:?} is too near to {first:?}");
        drop(stop);
    }

    #[test]
    fn another_version_of_the_game_is_said_at_once() {
        let (invite, stop) = member((0, 0), Vec::new(), "other rules".into());
        let answer = arrive(invite).join().unwrap();
        assert!(answer.unwrap_err().contains("another version"));
        drop(stop);
    }
}
