use faucet::{Error, Faucet, FaucetClient, MOST};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{Address, Env};

fn world() -> (Env, FaucetClient<'static>, Address) {
    let env = Env::default();
    let token = env.register_stellar_asset_contract_v2(Address::generate(&env)).address();
    let faucet = env.register(Faucet, (token.clone(),));
    // Only once: afterwards, no signature is asked nor given.
    StellarAssetClient::new(&env, &token).mock_all_auths().set_admin(&faucet);
    env.set_auths(&[]);
    (env.clone(), FaucetClient::new(&env, &faucet), token)
}

#[test]
fn anyone_can_take_some() {
    let (env, faucet, token) = world();
    let somebody = Address::generate(&env);
    faucet.drip(&somebody, &MOST);
    faucet.drip(&somebody, &1);
    assert_eq!(TokenClient::new(&env, &token).balance(&somebody), MOST + 1);
    assert_eq!(faucet.token(), token);
}

#[test]
fn amounts_have_limits() {
    let (env, faucet, _) = world();
    let somebody = Address::generate(&env);
    for amount in [0, -1, MOST + 1, i128::MAX] {
        assert_eq!(faucet.try_drip(&somebody, &amount), Err(Ok(Error::BadAmount)));
    }
}

#[test]
fn nobody_else_can_create_the_token() {
    let (env, _, token) = world();
    let somebody = Address::generate(&env);
    assert!(StellarAssetClient::new(&env, &token).try_mint(&somebody, &1).is_err());
}
