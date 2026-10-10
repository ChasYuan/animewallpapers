//! 服务替身只返回规范化证据，不代表任一真实站点的 HTTP／认证契约。
use anime_wallpaper::{
    auth::{
        AccountIdentity, AuthSessions, IdentityEvidence, RemoteVoteState, VoteEvidence,
        VoteObservation, VoteSemantics,
    },
    core::Site,
};

struct SimulatedService {
    identity: AccountIdentity,
    score: i32,
}

impl SimulatedService {
    fn new(site: Site, user_id: u64) -> Self {
        Self {
            identity: AccountIdentity {
                site,
                remote_user_id: user_id,
            },
            score: 3,
        }
    }
    fn authenticate(&self) -> IdentityEvidence {
        IdentityEvidence::Authenticated(self.identity.clone())
    }
    fn vote(&self, post_id: u64) -> VoteEvidence {
        VoteEvidence {
            account: self.identity.clone(),
            post_id,
            observation: VoteObservation::Confirmed {
                score: self.score,
                favorite: None,
            },
        }
    }
}

fn login(sessions: &mut AuthSessions, service: &SimulatedService) {
    let attempt = sessions
        .begin_login(service.identity.site, Some(service.identity.remote_user_id))
        .unwrap();
    assert_eq!(
        sessions
            .complete_login(attempt, service.authenticate())
            .unwrap(),
        service.identity
    );
}

fn simulated_semantics(site: Site) -> VoteSemantics {
    // 仅模拟候选耦合模型；真实站点尚未确认采用这些值。
    VoteSemantics::new(site, vec![0, 1, 2, 3], Some(3)).unwrap()
}

#[test]
fn authenticated_identity_and_current_vote_are_account_bound() {
    for site in [Site::Yandere, Site::Konachan] {
        let service = SimulatedService::new(site, 101);
        let mut sessions = AuthSessions::default();
        login(&mut sessions, &service);
        let read = sessions.vote_read(site, 42).unwrap();
        assert_eq!(
            sessions
                .complete_vote_read(read, service.vote(42), &simulated_semantics(site))
                .unwrap(),
            RemoteVoteState {
                account: service.identity.clone(),
                post_id: 42,
                my_vote: Some(3),
                favorite: Some(true),
            }
        );
    }
}

#[test]
fn public_success_rejection_and_network_failure_do_not_authenticate() {
    let mut sessions = AuthSessions::default();
    for (evidence, code) in [
        (IdentityEvidence::Public, "identity_unverified"),
        (IdentityEvidence::Rejected, "credentials_rejected"),
        (IdentityEvidence::Unavailable, "network"),
    ] {
        let attempt = sessions.begin_login(Site::Yandere, None).unwrap();
        assert_eq!(
            sessions.complete_login(attempt, evidence).unwrap_err().code,
            code
        );
        assert!(sessions.identity(Site::Yandere).is_none());
        assert_eq!(
            sessions.vote_read(Site::Yandere, 42).err().unwrap().code,
            "login_required"
        );
    }
}

#[test]
fn wrong_user_site_and_missing_stable_id_are_rejected() {
    let mut sessions = AuthSessions::default();
    for service in [
        SimulatedService::new(Site::Yandere, 202),
        SimulatedService::new(Site::Konachan, 101),
        SimulatedService::new(Site::Yandere, 0),
    ] {
        let attempt = sessions.begin_login(Site::Yandere, Some(101)).unwrap();
        assert_eq!(
            sessions
                .complete_login(attempt, service.authenticate())
                .unwrap_err()
                .code,
            "identity_mismatch"
        );
        assert!(sessions.identity(Site::Yandere).is_none());
    }
}

#[test]
fn late_login_and_replayed_completion_cannot_replace_current_account() {
    let mut sessions = AuthSessions::default();
    let old = sessions.begin_login(Site::Yandere, Some(101)).unwrap();
    let new = sessions.begin_login(Site::Yandere, Some(202)).unwrap();
    let service = SimulatedService::new(Site::Yandere, 202);
    sessions
        .complete_login(new.clone(), service.authenticate())
        .unwrap();
    assert_eq!(
        sessions
            .complete_login(
                old,
                SimulatedService::new(Site::Yandere, 101).authenticate()
            )
            .unwrap_err()
            .code,
        "cancelled"
    );
    assert_eq!(
        sessions
            .complete_login(new, IdentityEvidence::Rejected)
            .unwrap_err()
            .code,
        "cancelled"
    );
    assert_eq!(sessions.identity(Site::Yandere), Some(&service.identity));
}

#[test]
fn switching_logout_and_relogin_invalidate_old_private_reads() {
    let mut sessions = AuthSessions::default();
    let service = SimulatedService::new(Site::Yandere, 101);
    login(&mut sessions, &service);
    let read = sessions.vote_read(Site::Yandere, 42).unwrap();
    let attempt = sessions.begin_login(Site::Yandere, Some(202)).unwrap();
    assert!(sessions.identity(Site::Yandere).is_none());
    assert_eq!(
        sessions
            .complete_vote_read(read, service.vote(42), &simulated_semantics(Site::Yandere))
            .unwrap_err()
            .code,
        "cancelled"
    );
    sessions.logout(Site::Yandere).unwrap();
    assert_eq!(
        sessions
            .complete_login(attempt, service.authenticate())
            .unwrap_err()
            .code,
        "cancelled"
    );
    login(&mut sessions, &service);
    let read = sessions.vote_read(Site::Yandere, 42).unwrap();
    sessions.logout(Site::Yandere).unwrap();
    login(&mut sessions, &service);
    assert_eq!(
        sessions
            .complete_vote_read(read, service.vote(42), &simulated_semantics(Site::Yandere))
            .unwrap_err()
            .code,
        "cancelled"
    );
}

#[test]
fn one_site_logout_does_not_invalidate_the_other_site() {
    let mut sessions = AuthSessions::default();
    let yandere = SimulatedService::new(Site::Yandere, 101);
    let konachan = SimulatedService::new(Site::Konachan, 101);
    login(&mut sessions, &yandere);
    login(&mut sessions, &konachan);
    let read = sessions.vote_read(Site::Konachan, 42).unwrap();
    sessions.logout(Site::Yandere).unwrap();
    assert!(
        sessions
            .complete_vote_read(
                read,
                konachan.vote(42),
                &simulated_semantics(Site::Konachan)
            )
            .is_ok()
    );
    assert_eq!(sessions.identity(Site::Konachan), Some(&konachan.identity));
}

#[test]
fn private_vote_cannot_cross_user_site_post_or_contract() {
    let mut sessions = AuthSessions::default();
    let service = SimulatedService::new(Site::Yandere, 101);
    login(&mut sessions, &service);
    for evidence in [
        SimulatedService::new(Site::Yandere, 202).vote(42),
        SimulatedService::new(Site::Konachan, 101).vote(42),
        service.vote(43),
    ] {
        let read = sessions.vote_read(Site::Yandere, 42).unwrap();
        assert_eq!(
            sessions
                .complete_vote_read(read, evidence, &simulated_semantics(Site::Yandere))
                .unwrap_err()
                .code,
            "identity_mismatch"
        );
    }
    let read = sessions.vote_read(Site::Yandere, 42).unwrap();
    assert_eq!(
        sessions
            .complete_vote_read(read, service.vote(42), &simulated_semantics(Site::Konachan))
            .unwrap_err()
            .code,
        "contract"
    );
}

#[test]
fn unknown_is_distinct_from_confirmed_zero_and_coupling_is_explicit() {
    let mut sessions = AuthSessions::default();
    let mut service = SimulatedService::new(Site::Yandere, 101);
    login(&mut sessions, &service);
    let read = sessions.vote_read(Site::Yandere, 42).unwrap();
    let mut evidence = service.vote(42);
    evidence.observation = VoteObservation::Unknown;
    let state = sessions
        .complete_vote_read(read, evidence, &simulated_semantics(Site::Yandere))
        .unwrap();
    assert_eq!((state.my_vote, state.favorite), (None, None));
    for score in 0..=3 {
        service.score = score;
        let read = sessions.vote_read(Site::Yandere, 42).unwrap();
        let state = sessions
            .complete_vote_read(read, service.vote(42), &simulated_semantics(Site::Yandere))
            .unwrap();
        assert_eq!(
            (state.my_vote, state.favorite),
            (Some(score), Some(score == 3))
        );
    }
    let independent = VoteSemantics::new(Site::Yandere, vec![0, 1, 2, 3], None).unwrap();
    let read = sessions.vote_read(Site::Yandere, 42).unwrap();
    let state = sessions
        .complete_vote_read(read, service.vote(42), &independent)
        .unwrap();
    assert_eq!((state.my_vote, state.favorite), (Some(3), None));
}

#[test]
fn invalid_scores_contradictory_favorites_and_bad_semantics_fail_closed() {
    let mut sessions = AuthSessions::default();
    let service = SimulatedService::new(Site::Yandere, 101);
    login(&mut sessions, &service);
    for observation in [
        VoteObservation::Confirmed {
            score: 99,
            favorite: None,
        },
        VoteObservation::Confirmed {
            score: 3,
            favorite: Some(false),
        },
        VoteObservation::Confirmed {
            score: 0,
            favorite: Some(true),
        },
    ] {
        let mut evidence = service.vote(42);
        evidence.observation = observation;
        let read = sessions.vote_read(Site::Yandere, 42).unwrap();
        assert_eq!(
            sessions
                .complete_vote_read(read, evidence, &simulated_semantics(Site::Yandere))
                .unwrap_err()
                .code,
            "contract"
        );
    }
    for scores in [vec![], vec![0, 0], (0..33).collect()] {
        assert!(VoteSemantics::new(Site::Yandere, scores, None).is_err());
    }
    assert!(VoteSemantics::new(Site::Yandere, vec![0, 1], Some(3)).is_err());
    assert!(sessions.begin_login(Site::Yandere, Some(0)).is_err());
    assert!(sessions.vote_read(Site::Yandere, 0).is_err());
}
