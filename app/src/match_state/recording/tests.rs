use crate::match_state::MatchState;
use crate::skirmish::SoloSetup;
use rise_core::{
    Command, FactionId, Nation, TICKS_PER_SECOND, TechTrack, Tick,
    sim::{PRESTIGE_SECONDS, VictoryRule},
};
use rise_net::{TICKS_PER_TURN, TurnBatch};

fn final_seconds(seconds: u32) -> MatchState {
    let mut setup = SoloSetup::new(Nation::Rome);
    setup.settings.victory = VictoryRule::Prestige;
    let mut game = MatchState::skirmish(16, "Iris", setup);
    game.world.tick = Tick(u64::from((PRESTIGE_SECONDS - seconds) * TICKS_PER_SECOND));
    game
}

#[test]
fn a_finished_match_replays_paused_plans_and_live_commands_through_multiple_seeks()
-> Result<(), &'static str> {
    let mut game = final_seconds(34);
    let initial = game.world.clone();
    let origin = initial.tick;
    game.pending_commands
        .push(Command::research(TechTrack::Civic));
    game.plan_solo();
    game.pending_commands
        .push(Command::research(TechTrack::Science));
    game.tick_solo();
    let first = game.world.clone();
    assert!(game.replay().is_none());
    while game.world.winner.is_none() && game.world.tick.0 < origin.0 + 700 {
        game.tick_solo();
    }
    let mut playback = game.replay().unwrap().open()?;
    assert_eq!(playback.game.world, initial);
    playback.advance()?;
    assert_eq!(playback.game.world, first);
    let mut midpoint = None;
    while playback.position() < playback.end() {
        playback.advance()?;
        if playback.position().0 == origin.0 + 15 * u64::from(TICKS_PER_SECOND) {
            midpoint = Some(playback.game.world.clone());
        }
    }
    assert_eq!(playback.game.world, game.world);
    let midway = midpoint.unwrap();
    let mut reopened = game.replay().unwrap().open()?;
    reopened.seek_from_nearest(midway.tick)?;
    assert_eq!(reopened.position(), midway.tick);
    assert_eq!(reopened.game.world, midway);
    playback.seek_from_nearest(midway.tick)?;
    assert_eq!(playback.game.world, midway);
    playback.watch(FactionId(1));
    playback.seek_from_nearest(origin)?;
    assert_eq!(playback.game.world, initial);
    assert_eq!(playback.game.local_faction, FactionId(1));
    while playback.position() < playback.end() {
        playback.advance()?;
    }
    assert_eq!(playback.game.world, game.world);
    Ok(())
}

#[test]
fn a_resynced_lockstep_replay_uses_confirmed_orders_and_ai_takeovers() -> Result<(), &'static str> {
    let mut game = final_seconds(8);
    game.ai_factions.clear();
    game.tick_solo();
    let anchor = game.world.clone();
    game.resync_world(anchor.clone());
    let mut turn = 0;
    while game.world.winner.is_none() && turn < 100 {
        game.committed_turns.push_back(TurnBatch {
            turn,
            ai_takeovers: if turn == 2 {
                vec![FactionId(1)]
            } else {
                vec![]
            },
            commands: if turn == 0 {
                vec![(FactionId(0), Command::research(TechTrack::Commerce))]
            } else {
                vec![]
            },
        });
        for _ in 0..TICKS_PER_TURN {
            assert!(game.tick_lockstep());
        }
        turn += 1;
    }
    let mut playback = game.replay().unwrap().open()?;
    assert_eq!(playback.game.world, anchor);
    while playback.position() < playback.end() {
        playback.advance()?;
    }
    assert_eq!(playback.game.world.checksum(), game.world.checksum());
    Ok(())
}

#[test]
fn playback_reports_divergence_instead_of_silently_showing_a_different_outcome()
-> Result<(), &'static str> {
    let mut game = final_seconds(1);
    for _ in 0..TICKS_PER_SECOND {
        game.tick_solo();
    }
    let mut recorded = game.replay().unwrap();
    recorded.checksum[0] ^= 1;
    let mut playback = recorded.open()?;
    for _ in 1..TICKS_PER_SECOND {
        playback.advance()?;
    }
    assert!(playback.advance().is_err());
    Ok(())
}
