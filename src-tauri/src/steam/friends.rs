//! The friend list Steam keeps on this computer: `userdata/<account>/config/localconfig.vdf`.

use super::vdf;

pub struct Friend {
    /// The 32-bit account number, the same the site signs players in with.
    pub id: u32,
    pub name: String,
    /// The picture Steam shows for them, as an address on its public servers.
    pub avatar: Option<String>,
}

/// The friends in the text of `localconfig.vdf`. Groups (they have a tag) and the player are left out.
pub fn parse(text: &str, me: u32) -> Option<Vec<Friend>> {
    let file = vdf::parse(text).ok()?;
    let block = file.get("UserLocalConfigStore")?.get("friends")?;
    let friends = block.entries().iter().filter_map(|(key, v)| {
        let id: u32 = key.parse().ok().filter(|n| *n != 0 && *n != me)?;
        let name = v.get("name")?.as_str()?.trim();
        let group = v.get("tag").and_then(|t| t.as_str()).is_some_and(|t| !t.is_empty());
        let avatar = v
            .get("avatar")
            .and_then(|a| a.as_str())
            .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()) && h.bytes().any(|b| b != b'0'))
            .map(|h| format!("https://avatars.steamstatic.com/{h}_medium.jpg"));
        (!name.is_empty() && !group).then(|| Friend { id, name: name.to_string(), avatar })
    });
    Some(friends.collect())
}

/// The list of one account; `None` when Steam keeps nothing about it here.
pub fn of(account: u32) -> Option<Vec<Friend>> {
    super::locate::steam_roots().iter().find_map(|root| {
        let file = root.join("userdata").join(account.to_string()).join("config").join("localconfig.vdf");
        parse(&String::from_utf8_lossy(&std::fs::read(file).ok()?), account)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_read_and_groups_and_the_player_are_not() {
        let t = r#""UserLocalConfigStore" { "Friends" {
            "PersonaName" "Me"
            "7" { "name" "Me" }
            "11" { "name" "One \"x\"" "avatar" "ab" }
            "12" { "name" "Club" "tag" "CL" }
            "13" { "avatar" "cd" }
        } }"#;
        let found: Vec<_> = parse(t, 7).unwrap().into_iter().map(|f| (f.id, f.name)).collect();
        assert_eq!(found, [(11, "One \"x\"".to_string())]);
        assert!(parse("\"UserLocalConfigStore\" { }", 7).is_none());
        assert!(parse("not a file", 7).is_none());
    }

    /// Says only how many were read: `--ignored live_friends`.
    #[test]
    #[ignore]
    fn live_friends() {
        let roots = super::super::locate::steam_roots();
        let accounts = roots.iter().filter_map(|r| std::fs::read_dir(r.join("userdata")).ok()).flatten().flatten();
        let (mut files, mut read) = (0, 0);
        for a in accounts {
            let Some(id) = a.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
            if a.path().join("config").join("localconfig.vdf").is_file() {
                files += 1;
                read += usize::from(of(id).is_some_and(|f| !f.is_empty()));
            }
        }
        println!("friend files: {files}, read with friends: {read}");
    }
}
