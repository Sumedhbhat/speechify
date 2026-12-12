use speechify_core::format::restart::*;
use speechify_core::format::Edits;

fn run(text: &str) -> String {
    apply(text, &mut Edits::default())
}

#[test]
fn a_phrase_said_again_with_more_detail_keeps_only_the_second_try() {
    for (said, meant) in [
        (
            "Let's merge the latest branch, latest master branch into this branch, please.",
            "Let's merge the latest master branch into this branch, please.",
        ),
        (
            "Send it to the team, the design team by Friday.",
            "Send it to the design team by Friday.",
        ),
        (
            "Let's run the tests, run the integration tests before we push.",
            "Let's run the integration tests before we push.",
        ),
        (
            "Let's merge the latest branch, latest master branch into this branch and push the changes.",
            "Let's merge the latest master branch into this branch and push the changes.",
        ),
        (
            "Let's merge the latest branch, latest master branch into this branch, please, and rerun the tests.",
            "Let's merge the latest master branch into this branch, please, and rerun the tests.",
        ),
        (
            "Send it to the team, the design team by Friday with the slides.",
            "Send it to the design team by Friday with the slides.",
        ),
        (
            "Move the file, the config file to the new folder and update the paths.",
            "Move the config file to the new folder and update the paths.",
        ),
        (
            "send it to the team, the design team by friday with the slides and then ping me",
            "send it to the design team by friday with the slides and then ping me",
        ),
        (
            "We should run the tests, run the integration tests before we push.",
            "We should run the integration tests before we push.",
        ),
        (
            "Let's rebase on main, on the latest main and then push.",
            "Let's rebase on the latest main and then push.",
        ),
        (
            "Can you open the, can you open the settings page for the models?",
            "Can you open the settings page for the models?",
        ),
        ("I think we need to, we need to talk.", "I think we need to talk."),
        ("Run the tests, run the unit tests.", "Run the unit tests."),
        ("Fix it.\nThe readme, the main readme.", "Fix it.\nThe main readme."),
    ] {
        assert_eq!(run(said), meant, "{said}");
    }
}

#[test]
fn deliberate_repetition_and_lists_are_kept() {
    for text in [
        "He had had enough, very very much.",
        "Merge the latest branch and the master branch into this one.",
        "Check the logs, the metrics and the traces.",
        "Thank you, thank you so much for coming.",
        "We tested it on Tuesday, on Wednesday and on Thursday.",
        "Send it to the team, the one that owns billing, by Friday.",
        "It is a long, long road ahead.",
        "No, no, that is not what I meant.",
        "Run the unit tests, then run the integration tests.",
        "Run the unit tests, run the integration tests.",
        "Feed the cats, the dogs and cats.",
        "Ask the team, the team's lead knows.",
        "I know you, I know you.",
        "go go go go go go go",
        "um uh um uh um uh um uh",
        "we need to we need to talk",
        "Let's merge the latest branch latest master branch into this branch",
        "Don't delete the branch, delete the remote branch.",
        "Don't restart the server, restart the dev server.",
        "Not the button, the blue button.",
        "Not this file, this other file.",
        "We know it works, we know it never works on Windows.",
        "It is working, it is not working.",
        "You know you don't know.",
        "I fixed the bug, the other bug is still open.",
        "Call the client, the new client wants a demo.",
        "Book the room, the big room is taken.",
        "Close the tab, the other tab stays open.",
        "Merge the PR, the second PR can wait.",
        "I said the date, the due date is Monday.",
        "Ship the fix, the fix isn't ready.",
        "Restart the server, the dev server crashed again.",
        "Merge the branch, the feature branch broke CI.",
        "I checked the test, the unit test failed.",
        "Tell the team, the design team said yes.",
        "Check the logs, the server logs show errors.",
        "Call the office, the main office closes at five.",
        "Fix the build, the nightly build keeps failing.",
        "Pack the charger, the phone charger and the cable.",
        "The team, the design team, and the PM.",
        "Ask the team, the team’s support team knows the answer.",
        "Invite the team and the design team and the sales team.",
        "She said \"the team.\" The design team is ready.",
        "Restart the dev server, the dev server crashed again.",
        "Tell the design team, the design team said yes.",
        "Check the server logs, the server logs show errors.",
        "Merge the feature branch, the feature branch broke CI.",
        "Call the main office, the main office closes at five.",
        "I fixed the login page, the login page crashed on Safari.",
        "We found the bug in the parser, the bug in the parser broke the build.",
        "Check the logs, the server logs from yesterday show errors.",
        "Book the room, the big room on the third floor is taken.",
        "Restart the server, the dev server in the cluster crashed.",
        "Fix the build, the nightly build on Linux keeps failing.",
        "I checked the test, the unit test for parsing failed.",
        "Ask the team, the design team at work knows.",
        "Send the file, the final file to Ravi was wrong.",
        "Pick the date, the due date and then we talked.",
        "I'm sorry, I'm so sorry.",
        "It's good, it's really good.",
        "I love you, I really love you.",
        "We won, we actually won.",
        "She was tired, she was very tired.",
        "It hurts, it really hurts.",
        "I'm proud of you, I'm so proud of you.",
        "That was close, that was way too close.",
        "The view, the truly great view.",
        "Come on in, come on in and sit down.",
        "That's what it is, that's what it is today.",
        "Here it is, here it is everyone.",
        "Look at this, look at this one.",
        "I sent the file, the final file to Ravi got lost.",
        "Pick the date, the due date and then we left.",
        "It was a disaster, a complete disaster.",
        "It was a mistake, a big mistake.",
        "This is a problem, a real problem.",
        "That's a lie, a total lie.",
        "The launch was a success, a huge success.",
        "It's the truth, the honest truth.",
        "That's the point, the whole point.",
        "I got the job, the dream job.",
        "We need a break, a long break.",
        "What a day, what a beautiful day.",
        "I can't wait, I can't wait to see you.",
        "Can you help me, can you help me please?",
        "Let's go home, let's go home now.",
        "One more time, one more time please.",
        "Never again, never ever again.",
        "I love my wife, my beautiful wife.",
        "Meet my friend, my best friend.",
        "Happy birthday to my sister, my favorite sister.",
        "Thank you to my mom, my amazing mom.",
        "I miss the old days, the good old days.",
        "Welcome to the family, the whole family.",
        "Congrats to the team, the entire team.",
        "Here's to the team, the best team.",
        "I'm the one, the only one.",
        "I'm the king, the real king.",
        "Check the logs, the server has logs.",
        "Book the rooms, the big rooms by the entrance cost extra.",
        "I want the rooms, the two rooms by the stairs cost extra.",
        "Grab the chairs, the folding chairs by the wall need the cushions.",
        "Send it to the team, the design team by Friday — costs extra.",
        "I booked the room, the corner room by the lobby all fills up fast.",
        "Book the room, the big room by the entrance costs extra.",
        "Send the file, the final file to Ravi contains errors.",
        "Book the room, the big room by the lobby, unfortunately, is occupied.",
        "Run the tests. Run the integration tests.",
        "The plan, the outline of the plan.",
        "Read it, then read it again.",
        "",
    ] {
        assert_eq!(run(text), text, "{text}");
    }
}

#[test]
fn counts_each_restart() {
    let mut edits = Edits::default();
    assert_eq!(
        apply(
            "Open the report, the quarterly report before lunch and the doc, the team doc",
            &mut edits
        ),
        "Open the quarterly report before lunch and the team doc"
    );
    assert_eq!(edits.backtracks, 2);
}
