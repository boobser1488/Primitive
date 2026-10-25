# bad_engine_audio

Sound for a game, from the device callback up: a mixer that runs on the
audio thread without allocating or blocking (voices, panning, a peak
limiter, an underwater filter, a fade for a stolen voice), a composer that
writes music one note ahead of the speaker on a thread of its own and
never repeats where a loop would, an underrun watch that notices a late
callback on every backend, thread priority on Windows, Ogg Vorbis and WAV
clips, and an output device that turns every failure into silence and a
game that runs.

The composer is an algorithm with no music in it. A game hands it a
`MotifBook` -- its phrases and, for each of its moods, a recipe of scale,
progression, gaps and palette -- and the composer decides which phrase,
where in it, at which octave, over which chord and how loud. The book is
the game's art and lives in the game.

**This crate was written by an AI (Claude, by Anthropic) at its author's
direction.** No human has independently reviewed the code. It runs a game
and has tests, which does not make it correct, secure or fit for your
purpose: review it before serious use.

Licence: MIT (see `../LICENSE`). It ships with no sounds and no music.
