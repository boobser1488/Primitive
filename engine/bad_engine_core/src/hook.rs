//! **Chains**: how a mod wraps or replaces a function of the game it is
//! loaded into, with the game's own function at the bottom.
//!
//! Moved out of the game whole (`hook!` and its helper): nothing in it knows
//! what is being wrapped. A game declares its chains with it and a mod
//! reaches them through the game's re-export, `$crate` inside the macro
//! naming this crate whichever name the mod gave its dependencies.

/// Declares one **chain**: a function of the game a mod may wrap or
/// replace, and the native one it falls through to.
///
/// ```ignore
/// hook! {
///     /// One step of the player's body.
///     pub mod player_step: fn(player: &mut Player, dt: f32);
/// }
/// ```
///
/// gives a module `player_step` with
///
/// * `Wrap` -- what a mod writes: `fn(&mut Player, f32, &Next) -> ()`. It
///   calls `next.call(player, dt)` to run whatever is under it (another
///   mod's wrap, or the game's own function), or does not, and then it has
///   replaced it;
/// * `Hook` -- what the host keeps: `wrap(owner, f)` and
///   `call(native, args...)`.
///
/// **Why a chain and not a slot.** A slot holding one function pointer is
/// a replacement, and two mods that both want the player's step would be a
/// fight decided by load order, the loser silently gone. A chain gives
/// each a `next`, so a low-gravity mod and a slippery-boots mod both run;
/// one that truly wants to replace simply does not call it. That is
/// Mixin's `@Inject` and `@Overwrite` in one shape.
///
/// **Why the native function is passed at the call and not stored.** The
/// call site names it, so with nothing wrapped the call is `native(args)`
/// behind one test of an empty vector -- the compiler sees the function
/// and inlines it as it did before there were mods. A stored pointer would
/// be an indirect call on every step of every player whether anyone had
/// wrapped it or not.
///
/// The last wrap registered runs first (it is outermost): a mod loaded
/// after another is the one that sees the other's result.
#[macro_export]
macro_rules! hook {
    ($(#[$meta:meta])* $vis:vis mod $name:ident: fn($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;) => {
        $(#[$meta])*
        // `dead_code`: a chain declared for one caller (a test's) need not
        // use every method the macro gives it.
        #[allow(unused_imports, dead_code, clippy::all)]
        $vis mod $name {
            use super::*;

            /// What the chain returns.
            pub type Ret = $crate::__hook_ret!($($ret)?);
            /// The game's own function, which the chain ends in.
            pub type Native = fn($($ty),*) -> Ret;
            /// What a mod writes.
            pub type Wrap = fn($($ty,)* &Next<'_>) -> Ret;

            /// The rest of the chain under a wrap.
            #[derive(Clone, Copy)]
            pub struct Next<'h> {
                rest: &'h [Wrap],
                native: Native,
            }

            impl<'h> Next<'h> {
                /// Runs what is under this wrap: the next mod's, or the
                /// game's own function.
                #[inline]
                pub fn call(&self, $($arg: $ty),*) -> Ret {
                    match self.rest.split_first() {
                        None => (self.native)($($arg),*),
                        Some((first, rest)) => first($($arg,)* &Next { rest, native: self.native }),
                    }
                }
            }

            /// The chain as the host keeps it.
            #[derive(Clone, Default)]
            pub struct Hook {
                wraps: Vec<Wrap>,
                owners: Vec<String>,
            }

            impl Hook {
                /// Puts `wrap` outermost. `owner` is the mod's name, for
                /// the report of who wraps what.
                pub fn wrap(&mut self, owner: &str, wrap: Wrap) {
                    self.wraps.insert(0, wrap);
                    self.owners.insert(0, owner.to_string());
                }

                /// Nothing wraps it: the call is the game's own function.
                #[inline]
                pub fn is_native(&self) -> bool {
                    self.wraps.is_empty()
                }

                /// Who wraps it, outermost first.
                pub fn owners(&self) -> &[String] {
                    &self.owners
                }

                /// Runs the chain, ending in `native`.
                #[inline(always)]
                pub fn call(&self, native: Native, $($arg: $ty),*) -> Ret {
                    if self.wraps.is_empty() {
                        native($($arg),*)
                    } else {
                        Next { rest: &self.wraps, native }.call($($arg),*)
                    }
                }
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __hook_ret {
    () => { () };
    ($ret:ty) => { $ret };
}
