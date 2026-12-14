//! Runs a User search: asks each site about each username, a few at a time,
//! and sends every answer to the window as it arrives. Nothing but the
//! username goes to each site.

use std::io::Read;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use kesteral_core::usersearch::{self, Check, Hit, Lookup, Outcome, MAX_USERNAMES};
use tauri::{AppHandle, Emitter};

pub const EVENT: &str = "user-search";
const WORKERS: usize = 8;
const BODY_LIMIT: u64 = 512 * 1024;
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const PLAIN_UA: &str = "Kesteral";

/// The search allowed to keep going. A new search or Stop replaces it.
static CURRENT: AtomicU32 = AtomicU32::new(0);

pub fn stop() {
    CURRENT.store(0, Ordering::SeqCst);
}

/// Checks every username on every site. Returns how many checks were made.
pub fn run(app: &AppHandle, run: u32, usernames: &[String]) -> Result<usize, String> {
    let usernames = usersearch::usernames_from(usernames.iter().map(String::as_str));
    if usernames.is_empty() {
        return Err("Add a username to search for. Use letters, numbers, dots, dashes or underscores.".into());
    }
    let usernames = &usernames[..usernames.len().min(MAX_USERNAMES)];
    CURRENT.store(run, Ordering::SeqCst);
    let live = || CURRENT.load(Ordering::SeqCst) == run;

    let jobs: Vec<(&String, &'static Lookup, Check)> = usernames
        .iter()
        .flat_map(|u| usersearch::automatic().filter_map(move |l| l.check.map(|c| (u, l, c))))
        .collect();
    let total = jobs.len();
    let queue = Mutex::new(jobs.into_iter());
    let agent = |ua: &str| ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent(ua).build();
    let (browser, plain) = (agent(BROWSER_UA), agent(PLAIN_UA));

    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                while live() {
                    let Some((username, lookup, check)) = queue.lock().ok().and_then(|mut q| q.next()) else {
                        break;
                    };
                    let outcome = ask(if check.browser { &browser } else { &plain }, check, username);
                    if !live() {
                        break;
                    }
                    let _ = app.emit(
                        EVENT,
                        Hit {
                            run,
                            username: username.clone(),
                            site: lookup.site.to_string(),
                            url: usersearch::fill(lookup.profile, username),
                            outcome,
                        },
                    );
                }
            });
        }
    });
    if live() {
        CURRENT.store(0, Ordering::SeqCst);
    }
    Ok(total)
}

fn ask(agent: &ureq::Agent, check: Check, username: &str) -> Outcome {
    let url = usersearch::fill(check.url, username);
    let request = |method: &str| {
        agent
            .request(method, &url)
            .set("Accept", "text/html,application/json;q=0.9,*/*;q=0.8")
            .set("Accept-Language", "en-US,en;q=0.9")
    };
    let response = match check.post {
        Some(template) => {
            let name = serde_json::to_string(username).unwrap_or_default();
            request("POST").set("Content-Type", "application/json").send_string(&template.replace("{}", &name))
        }
        None => request("GET").call(),
    };
    let (status, response) = match response {
        Ok(r) => (r.status(), r),
        Err(ureq::Error::Status(code, r)) => (code, r),
        Err(ureq::Error::Transport(_)) => return Outcome::Unknown("Couldn't reach the site".into()),
    };
    let mut body = Vec::new();
    if response.into_reader().take(BODY_LIMIT).read_to_end(&mut body).is_err() && status == 200 {
        return Outcome::Unknown("The site's answer was cut off".into());
    }
    usersearch::judge(check.detect, status, &String::from_utf8_lossy(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes online. Run by hand: `cargo test -p kesteral-tauri live_sites -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_sites() {
        let agent = |ua: &str| ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent(ua).build();
        let (browser, plain) = (agent(BROWSER_UA), agent(PLAIN_UA));
        let known = [
            ("GitHub", "torvalds"), ("X (Twitter)", "jack"), ("Roblox", "builderman"), ("Steam", "gabelogannewell"),
            ("Twitch", "ninja"), ("Telegram", "durov"), ("Trello", "trello"), ("YouTube", "mkbhd"), ("Chess.com", "hikaru"),
            ("Wikipedia", "Jimbo_Wales"), ("GitLab", "gitlab-bot"), ("Duolingo", "luis"), ("Hacker News", "pg"),
        ];
        let mut wrong = Vec::new();
        std::thread::scope(|s| {
            let handles: Vec<_> = usersearch::automatic()
                .map(|l| {
                    let (browser, plain) = (&browser, &plain);
                    s.spawn(move || {
                        let c = l.check.unwrap();
                        let a = if c.browser { browser } else { plain };
                        let fake = ask(a, c, "qzx7kv2ploj9wnt");
                        let real = known.iter().find(|(n, _)| *n == l.site).map(|(_, u)| ask(a, c, u));
                        (l.site, fake, real)
                    })
                })
                .collect();
            for h in handles {
                let (site, fake, real) = h.join().unwrap();
                println!("{site:14} fake={fake:?} real={real:?}");
                // A blocked check is reported honestly; only a wrong yes or no fails.
                if fake == Outcome::Found || real == Some(Outcome::NotFound) {
                    wrong.push(site);
                }
            }
        });
        assert!(wrong.is_empty(), "wrong answers: {wrong:?}");
    }
}

