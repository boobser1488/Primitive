// Login: one password per name, asked in a window before the world.
//
// The first time a name arrives it chooses a password, typed twice so a
// slipped finger does not lock its owner out. Every time after, it types
// it. A device that has logged in by password once is handed a key by the
// server and comes straight in after that -- the window is for a new
// phone, not for every evening.
//
// What this script does NOT do, on purpose: keep passwords. It never sees
// a hash and never makes one. `set_player_password`, `check_player_password`,
// `change_player_password` and `has_player_password` are the server's own, and so is the count of
// wrong answers that makes a guesser wait. A password arrives here as a
// `Secret`, which prints as *** -- log the answer while you are working
// on this and you will not find anybody's password in the log.
//
// While this plugin is on, nobody gets into the world before it says so:
// a plugin that answers `on_join_unverified` shuts the door by itself.
//
// Commands it adds:
//   /password       change your own password (asks the old one first)

// The language of the windows: "ru" or "en". The server cannot know which
// language each player's game speaks, so the server's owner chooses one.
fn language() { "ru" }

// The shortest password this plugin accepts. The server itself refuses
// anything under four characters whatever is written here.
fn shortest() { 6 }

fn say(key) {
    let ru = #{
        login_title: "Вход",
        login_text: "Это имя защищено паролем. Введите его.",
        new_title: "Новый игрок",
        new_text: "Придумайте пароль для этого имени. Он понадобится, если вы зайдёте с другого устройства.",
        change_title: "Смена пароля",
        password: "Пароль",
        again: "Повторите пароль",
        old: "Старый пароль",
        new_password: "Новый пароль",
        enter: "Войти",
        create: "Готово",
        change: "Сменить",
        wrong: "Неверный пароль.",
        mismatch: "Пароли не совпадают.",
        short: "Слишком короткий пароль: нужно хотя бы " + shortest() + " знаков.",
        failed: "Не получилось сохранить пароль, попробуйте другой.",
        closed: "Окно входа закрыто.",
        changed: "Пароль изменён. Остальные ваши устройства спросят его заново.",
    };
    let en = #{
        login_title: "Sign in",
        login_text: "This name is protected by a password. Type it.",
        new_title: "New player",
        new_text: "Choose a password for this name. You will need it to play from another device.",
        change_title: "Change password",
        password: "Password",
        again: "Repeat the password",
        old: "Old password",
        new_password: "New password",
        enter: "Enter",
        create: "Done",
        change: "Change",
        wrong: "Wrong password.",
        mismatch: "The two passwords differ.",
        short: "Too short: at least " + shortest() + " characters.",
        failed: "That password could not be kept; try another.",
        closed: "The sign-in window was closed.",
        changed: "Password changed. Your other devices will ask for it again.",
    };
    let table = if language() == "en" { en } else { ru };
    table[key]
}

// ---- the windows ----

fn ask_password(player, problem) {
    let window = [#{ text: say("login_text") }];
    if problem != "" { window.push(#{ text: problem }); }
    window.push(#{ password: say("password") });
    window.push(#{ button: say("enter") });
    open_form(player, "auth_login", say("login_title"), window);
}

fn ask_new_password(player, problem) {
    let window = [#{ text: say("new_text") }];
    if problem != "" { window.push(#{ text: problem }); }
    window.push(#{ password: say("password") });
    window.push(#{ password: say("again") });
    window.push(#{ button: say("create") });
    open_form(player, "auth_new", say("new_title"), window);
}

fn ask_change(player, problem) {
    let window = [];
    if problem != "" { window.push(#{ text: problem }); }
    window.push(#{ password: say("old") });
    window.push(#{ password: say("new_password") });
    window.push(#{ password: say("again") });
    window.push(#{ button: say("change") });
    open_form(player, "auth_change", say("change_title"), window);
}

// ---- the door ----

fn on_join_unverified(player, username) {
    if has_player_password(player) {
        ask_password(player, "");
    } else {
        ask_new_password(player, "");
    }
}

// The answers. The password boxes are always the last ones before the
// button, so they are counted from the end: a problem line above them
// moves everything else down and does not move them.
//
// A password is never checked here, only handed to the server, which
// answers in `on_password` below once the slow hash is done -- hashing it
// here would make every player on the server wait for it.
fn on_form_submit(player, form, button, values) {
    if form == "auth_login" {
        check_player_password(player, values[-2], "login");
    } else if form == "auth_new" {
        let first = values[-3];
        let second = values[-2];
        if first.len() < shortest() {
            ask_new_password(player, say("short"));
        } else if first != second {
            ask_new_password(player, say("mismatch"));
        } else {
            set_player_password(player, first, "new");
        }
    } else if form == "auth_change" {
        let old = values[-4];
        let first = values[-3];
        let second = values[-2];
        if first.len() < shortest() {
            ask_change(player, say("short"));
        } else if first != second {
            ask_change(player, say("mismatch"));
        } else {
            change_player_password(player, old, first, "change");
        }
    }
}

// The server's answer to one of the three above, named by the word it was
// handed. A guesser who keeps going is made to wait by the server itself;
// this only says "no".
fn on_password(player, then, ok) {
    if then == "login" {
        if ok {
            close_form(player, "auth_login");
            mark_verified(player);
        } else {
            ask_password(player, say("wrong"));
        }
    } else if then == "new" {
        if ok {
            close_form(player, "auth_new");
            mark_verified(player);
        } else {
            ask_new_password(player, say("failed"));
        }
    } else if then == "change" {
        if ok {
            close_form(player, "auth_change");
            tell(player, say("changed"));
        } else {
            ask_change(player, say("wrong"));
        }
    }
}

// Closing the sign-in window is leaving: there is nothing else to do at
// the door. Closing the change window is changing one's mind.
fn on_form_closed(player, form) {
    if (form == "auth_login" || form == "auth_new") && !is_verified(player) {
        kick(player, say("closed"));
    }
}

fn on_command(player, command, args) {
    if command == "password" {
        ask_change(player, "");
        return false;
    }
    return true;
}
