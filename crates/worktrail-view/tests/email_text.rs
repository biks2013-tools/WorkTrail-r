//! Carried from app/Tests/WorktreeKitTests/WorktreeKitTests.swift (EmailTextTests), and edge cases checked against
//! the Swift code.

use worktrail_view::email_text::{EmailLinks, EmailMeeting};

const INVITATION: &str = concat!(
    "Καλησπέρα, σας στέλνω πρόσκληση.\n",
    "\n",
    "________________________________________________________________________________\n",
    "Σύσκεψη Microsoft Teams\n",
    "Συμμετοχή: https://teams.microsoft.com/meet/386?p=nd<https://eur04.safelinks.protection.outlook.com/ap/t-5/?url=https%3A%2F%2Fteams.microsoft.com%2Fmeet%2F386%3Fp%3Dnd&data=05%7C02&reserved=0>\n",
    "Αναγνωριστικό σύσκεψης: 123 456 789\n",
    "Κωδικός πρόσβασης: Ab3dEf7G\n",
    "________________________________\n",
    "Χρειάζεστε βοήθεια;<https://eur04.safelinks.protection.outlook.com/?url=https%3A%2F%2Faka.ms%2FJoinTeamsMeeting&data=1>\n",
    "+30 21 0000 0000,,111222333#<tel:+302100000000,,111222333> Ελλάδα, Αθήνα\n",
    "________________________________________________________________________________",
);

#[test]
fn an_invitation_becomes_a_meeting_and_its_teams_block_goes() {
    let (meeting, rest) = EmailMeeting::extract(INVITATION);
    let meeting = meeting.expect("a meeting");
    assert_eq!(meeting.service.as_deref(), Some("Microsoft Teams"));
    assert_eq!(meeting.join.as_ref().map(|u| u.absolute_string()), Some("https://teams.microsoft.com/meet/386?p=nd"));
    assert_eq!(meeting.meeting_id.as_deref(), Some("123 456 789"));
    assert_eq!(meeting.passcode.as_deref(), Some("Ab3dEf7G"));
    assert_eq!(meeting.dial_in.as_deref(), Some("+30 21 0000 0000,,111222333# Ελλάδα, Αθήνα"));
    assert_eq!(rest, "Καλησπέρα, σας στέλνω πρόσκληση.");
}

#[test]
fn a_forwarded_appointment_gives_when_and_where() {
    let text = "-----Original Appointment-----\nSubject: Mtg\nWhen: Monday, September 28, 2026 3:00 PM-4:00 PM (UTC+02:00) Athens.\nWhere: Odos 1; Microsoft Teams Meeting\n\nSee you.";
    let (meeting, rest) = EmailMeeting::extract(text);
    let meeting = meeting.expect("a meeting");
    assert_eq!(meeting.when.as_deref(), Some("Monday, September 28, 2026 3:00 PM-4:00 PM (UTC+02:00) Athens."));
    assert_eq!(meeting.location.as_deref(), Some("Odos 1; Microsoft Teams Meeting"));
    assert_eq!(meeting.service, None);
    assert_eq!(rest, text);
    assert_eq!(EmailMeeting::extract("Just a message.\nNothing to see.").0, None);
}

#[test]
fn outlook_links_keep_their_words_and_open_the_real_address() {
    let text = "Mail someone@example.org<mailto:someone@example.org> | LinkedIn<https://eur04.safelinks.protection.outlook.com/?url=https%3A%2F%2Fwww.linkedin.com%2Fcompany%2Fexample%2F&data=05> and https://eur04.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.com%2Fa&data=1 end";
    assert_eq!(EmailLinks::plain(text), "Mail someone@example.org | LinkedIn and https://example.com/a end");
    let links: Vec<String> = EmailLinks::attributed(text).into_iter().filter_map(|run| run.link).map(|url| url.absolute_string().to_string()).collect();
    assert_eq!(links, ["mailto:someone@example.org", "https://www.linkedin.com/company/example/", "https://example.com/a"]);
}

// Edge cases. Every expected value below is what the Swift code gives (run on macOS).

fn esc(s: &str) -> String {
    s.replace('\r', "␍").replace('\n', "⏎")
}

fn meeting(text: &str) -> String {
    let (meeting, rest) = EmailMeeting::extract(text);
    let Some(m) = meeting else { return format!("nil / {}", esc(&rest)) };
    let or = |v: &Option<String>| esc(v.as_deref().unwrap_or("-"));
    format!(
        "svc={} when={} loc={} join={} id={} pass={} dial={} / {}",
        or(&m.service),
        or(&m.when),
        or(&m.location),
        m.join.as_ref().map_or("-", |u| u.absolute_string()),
        or(&m.meeting_id),
        or(&m.passcode),
        or(&m.dial_in),
        esc(&rest)
    )
}

#[test]
fn meeting_edge_cases_are_read_as_in_swift() {
    let invitation = "Καλησπέρα.\n\n________________________________________________________________________________\nΣύσκεψη Microsoft Teams\nΣυμμετοχή: https://teams.microsoft.com/meet/386?p=nd\nMeeting ID: 1 2\nPasscode: x\n";
    assert_eq!(meeting(invitation), "svc=Microsoft Teams when=- loc=- join=https://teams.microsoft.com/meet/386?p=nd id=1 2 pass=x dial=- / Καλησπέρα.");
    // A CRLF text: its rules end with "\r", so no Teams block is found (as in Swift).
    assert_eq!(
        meeting(&invitation.replace('\n', "\r\n")),
        "nil / Καλησπέρα.␍⏎␍⏎________________________________________________________________________________␍⏎Σύσκεψη Microsoft Teams␍⏎Συμμετοχή: https://teams.microsoft.com/meet/386?p=nd␍⏎Meeting ID: 1 2␍⏎Passcode: x"
    );
    assert_eq!(meeting("Πότε: Δευτέρα 10:00\nΠού: Αίθουσα 3"), "svc=- when=Δευτέρα 10:00 loc=Αίθουσα 3 join=- id=- pass=- dial=- / Πότε: Δευτέρα 10:00⏎Πού: Αίθουσα 3");
    assert_eq!(meeting("When:   \nWhere: x"), "svc=- when=- loc=x join=- id=- pass=- dial=- / When:   ⏎Where: x");
    assert_eq!(meeting("Join the meeting now\n__________"), "nil / Join the meeting now⏎__________");
    assert_eq!(
        meeting("__________\nMicrosoft Teams meeting\nJoin: https://teams.live.com/meet/9<https://teams.live.com/meet/9>\n_____\nmore\n__________\nafter"),
        "svc=Microsoft Teams when=- loc=- join=https://teams.live.com/meet/9 id=- pass=- dial=- / after"
    );
    assert_eq!(meeting(""), "nil / ");
}

#[test]
fn link_edge_cases_are_read_as_in_swift() {
    let runs = |text: &str| {
        EmailLinks::attributed(text)
            .into_iter()
            .map(|run| format!("[{}|{}]", esc(&run.text), run.link.as_ref().map_or("-", |u| u.absolute_string())))
            .collect::<String>()
    };
    for (input, plain, attributed) in [
        ("a<https://a.com>b<https://a.com> c", "a<https://a.com>b c", "[a<https://a.com>b|https://a.com][ c|-]"),
        ("x<mailto:>y", "x<mailto:>y", "[x<mailto:>y|-]"),
        ("<https://a.com><https://a.com>", "<https://a.com>", "[<https://a.com>|https://a.com]"),
        ("https://a.com https://a.com", "https://a.com https://a.com", "[https://a.com|https://a.com][ |-][https://a.com|https://a.com]"),
        ("a<https://a.com>https://a.com", "ahttps://a.com", "[ahttps://a.com|https://a.com]"),
        ("call <tel:+30%2021>", "call +30%2021", "[call |-][+30%2021|tel:+30%2021]"),
        ("Ά <mailto:Άννα@x.gr>", "Ά %CE%86%CE%BD%CE%BD%CE%B1@x.gr", "[Ά |-][%CE%86%CE%BD%CE%BD%CE%B1@x.gr|mailto:%CE%86%CE%BD%CE%BD%CE%B1@x.gr]"),
        ("x<http://[bad>y", "x<http://[bad>y", "[x<http://[bad>y|-]"),
        (
            "see https://x.safelinks.protection.outlook.com/?url=&a=1 ok",
            "see https://x.safelinks.protection.outlook.com/?url=&a=1 ok",
            "[see |-][https://x.safelinks.protection.outlook.com/?url=&a=1|https://x.safelinks.protection.outlook.com/?url=&a=1][ ok|-]",
        ),
        ("", "", ""),
    ] {
        assert_eq!(EmailLinks::plain(input), plain, "{input:?}");
        assert_eq!(runs(input), attributed, "{input:?}");
    }
    // A combining mark next to a link (Swift's runs, read by their scalars).
    assert_eq!(EmailLinks::plain("x<https://a.com>\u{301}"), "x\u{301}");
    assert_eq!(runs("x<https://a.com>\u{301}"), "[x|https://a.com][\u{301}|-]");
    assert_eq!(EmailLinks::plain(" \u{301}a<https://a.com>"), " \u{301}a");
    assert_eq!(runs(" \u{301}a<https://a.com>"), "[ |-][\u{301}a|https://a.com]");
    // The target of a Safe Links wrapper is taken whatever its scheme (as in Swift).
    assert_eq!(runs("Click<https://x.safelinks.protection.outlook.com/?url=javascript%3Aalert(1)>"), "[Click|javascript:alert(1)]");
    let urls: Vec<String> = EmailLinks::urls("a https://x.safelinks.protection.outlook.com/?url=https%3A%2F%2Fb.gr%2F%CE%B1 http://c.com/\"q\" https://d.com/x{y}")
        .iter()
        .map(|u| u.absolute_string().to_string())
        .collect();
    assert_eq!(urls, ["https://b.gr/%CE%B1", "http://c.com/", "https://d.com/x%7By%7D"]);
}

#[test]
fn greek_labels_match_decomposed_text_and_crlf_values_keep_their_return() {
    // Swift compares by canonical equivalence: "Πο\u{301}τε:" is "Πότε:".
    assert_eq!(
        meeting("Πο\u{301}τε: Δευτέρα\nΤοποθεσι\u{301}α: Αθήνα"),
        "svc=- when=Δευτέρα loc=Αθήνα join=- id=- pass=- dial=- / Πο\u{301}τε: Δευτέρα⏎Τοποθεσι\u{301}α: Αθήνα"
    );
    // CRLF is not normalized here: the values keep their "\r" (as in Swift).
    let (found, _) = EmailMeeting::extract("When: Mon\r\nWhere: Room\r\n");
    let found = found.expect("a meeting");
    assert_eq!((found.when.as_deref(), found.location.as_deref()), (Some("Mon\r"), Some("Room\r")));
}
