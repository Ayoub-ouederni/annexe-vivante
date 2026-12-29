//! Hands out the token of the demonstration, on the test network.
//!
//! The faucets of real test dollars give 20 every two hours, and the demonstration needs
//! thousands at once. So it has its own token, without any value, that anyone can take here.
//! The schedule contract does not know this one exists: it works with any Stellar asset.

#![no_std]

use soroban_sdk::{contract, contracterror, contractimpl, contracttype, token::StellarAssetClient, Address, Env};

/// The most one call gives: a million, with 7 decimals.
pub const MOST: i128 = 1_000_000 * 10_000_000;

const DAY: u32 = 17_280;

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    /// Nothing, less than nothing, or more than [`MOST`].
    BadAmount = 1,
}

#[contracttype]
enum Key {
    Token,
}

#[contract]
pub struct Faucet;

#[contractimpl]
impl Faucet {
    /// The faucet must then be made the administrator of the token.
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&Key::Token, &token);
    }

    pub fn token(env: Env) -> Address {
        env.storage().instance().get(&Key::Token).unwrap()
    }

    /// Creates `amount` for `to`, who needs a trustline if it is an ordinary account.
    pub fn drip(env: Env, to: Address, amount: i128) -> Result<(), Error> {
        if !(1..=MOST).contains(&amount) {
            return Err(Error::BadAmount);
        }
        env.storage().instance().extend_ttl(30 * DAY, 90 * DAY);
        StellarAssetClient::new(&env, &Self::token(env.clone())).mint(&to, &amount);
        Ok(())
    }
}
