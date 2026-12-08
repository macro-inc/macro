use super::*;

#[test]
fn each_refusal_has_its_own_exit_code() {
    let refusals = [
        (
            AdminError::Invalid {
                message: String::new(),
            },
            3,
        ),
        (
            AdminError::NotFound {
                message: String::new(),
            },
            4,
        ),
        (
            AdminError::Conflict {
                message: String::new(),
            },
            5,
        ),
        (
            AdminError::Refused {
                message: String::new(),
            },
            6,
        ),
        (AdminError::Unauthorized, 7),
        (
            AdminError::Unavailable {
                message: String::new(),
            },
            8,
        ),
        (
            AdminError::Upstream {
                message: String::new(),
            },
            8,
        ),
        (
            AdminError::NotYet {
                area: String::new(),
            },
            9,
        ),
        (
            AdminError::Busy {
                message: String::new(),
            },
            11,
        ),
        (AdminError::Internal, 1),
    ];

    for (error, code) in refusals {
        assert_eq!(Exit::of(&error) as u8, code, "{error:?}");
    }
    assert_eq!(Failure::not_confirmed().exit as u8, 10);
}

#[test]
fn env_names_one_environment_each() {
    assert!(matches!(Environment::from(Env::Dev), Environment::Develop));
    assert!(matches!(
        Environment::from(Env::Prod),
        Environment::Production
    ));
    assert!(matches!(Environment::from(Env::Local), Environment::Local));
}
