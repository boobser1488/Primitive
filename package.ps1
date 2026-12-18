# Builds a release and lays out a folder ready to zip and hand to someone.
#
#   .\package.ps1                 -> dist\Primitive-1.0.0
#   .\package.ps1 -Zip            -> also dist\primitive_win64.zip and the
#                                    server on its own, dist\primitive_server_win64.zip
#   .\package.ps1 -Zip -Unbranded -> dist\VoxelGame-1.0.0, dist\voxel_game_win64.zip
#
# `-Unbranded` is the same game with no name and no authors on it: see
# `Write-UnbrandedDocuments` below for what its folder carries, and
# `primitive_client/src/brand.rs` for what the feature changes inside the
# game. `-SkipBuild` lays the folder out from binaries already built, which
# is how the layout is checked without the half hour a release build takes.
#
# What ends up in there is deliberate. The two binaries (the client
# carries its own assets), the player's guide, the plugins folder and the flight mod under
# `mods/` -- and *no* settings files. Both binaries
# write their own on first run with every value present and commented in
# the README, which is a better starting point than whatever happened to
# be in the build directory. Shipping a config from a developer's machine
# is how a release ends up pointing at 127.0.0.1 forever.

param(
    [switch]$Zip,
    [switch]$Unbranded,
    [switch]$SkipBuild,
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

# ---- the unbranded build's papers ------------------------------------------
#
# What the folder of the build with no name on it carries instead of the
# normal five documents, and why each differs:
#
# * `LICENSE-APACHE` as it is: the licence's own text, which names nobody.
# * **Not `LICENSE`, `NOTICE` or `LICENSE-ASSETS`.** All three name the game
#   and its author -- that is what they are for -- and this build is the one
#   asked for without either. A `NOTICE` of its own instead, naming only the
#   work of others the game is built from.
# * `GUIDE.md` with the name taken out: "Primitive" becomes "Voxel Game",
#   the executables are called by their shipped names, and the part about
#   building from source goes, because the source is the one place the name
#   cannot be taken out of.
# * The plugins with their `author` lines dropped and the name replaced in
#   what they say to a player ("Welcome to ...!").
#
# Then everything written is read back, and a leftover "primitive" in any of
# it, or an author's name in an executable, stops the script. That check is
# the only thing that will notice when GUIDE grows a new mention of the name
# that none of the rules below knows about.
#
# Cyrillic is written as `\u` escapes, for the reason the GUIDE note further
# down gives: PowerShell 5.1 reads this file as the system codepage.

function Read-Utf8([string]$path) {
    [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::UTF8)
}

function Write-Utf8([string]$path, [string]$text) {
    [System.IO.File]::WriteAllText($path, $text, (New-Object System.Text.UTF8Encoding($false)))
}

function Get-UnbrandedGuide([string]$text) {
    # The "or build it from source" part of the installation section: a
    # heading, a line linking rustup, a cargo command and a warning, up to
    # the rule that ends the section.
    $text = [regex]::Replace($text, '(?ms)^### [^\r\n]*\r?\n\r?\n[^\r\n]*\(https://rustup\.rs\).*?(?=^---)', '')
    # "```cargo run -p primitive_server```, or primitive_server.exe from the
    # archive" -> "Run voxel_game_server.exe from the archive".
    $run = [regex]::Unescape('\u0417\u0430\u043f\u0443\u0441\u0442\u0438\u0442\u0435 ')
    $text = [regex]::Replace($text, '(?m)^```bash\r?\ncargo run --release -p primitive_server\r?\n```\r?\n\r?\n[^`\r\n]*', $run)
    # The other commands are the client's own switches.
    $text = $text.Replace('cargo run --release -p primitive_client -- ', 'voxel_game.exe ')
    $text = $text.Replace('primitive_client.exe', 'voxel_game.exe')
    $text = $text.Replace('primitive_server.exe', 'voxel_game_server.exe')
    $text.Replace('Primitive', 'Voxel Game')
}

function Write-UnbrandedDocuments([string]$target) {
    Copy-Item (Join-Path $root "LICENSE-APACHE") $target
    Write-Utf8 (Join-Path $target "GUIDE.md") (Get-UnbrandedGuide (Read-Utf8 (Join-Path $root "docs/player/GUIDE.md")))

    # Third parties only. The Rust crates' own licence texts are not in the
    # normal release either -- said here rather than pretended otherwise.
    $notice = @(
        "Voxel Game",
        "",
        "This program is built from the work of others, under their licences:",
        "",
        "* Rust crates from crates.io -- among them wgpu, winit, tokio, serde,",
        "  image, cpal and lewton -- each under its own licence, most of them",
        "  MIT or Apache-2.0. Their licence texts are not included in this",
        "  archive; each is published with its crate on crates.io.",
        "* The server's scripting engine, Rhai (MIT or Apache-2.0).",
        "* Sound recordings released under Creative Commons Zero (CC0).",
        "* The Android package also contains Google's GameActivity,",
        "  Copyright 2022 The Android Open Source Project, under the",
        "  Apache License 2.0, unmodified.",
        "",
        "The text of the Apache License 2.0 is in LICENSE-APACHE.",
        ""
    ) -join "`r`n"
    Write-Utf8 (Join-Path $target "NOTICE") $notice

    foreach ($file in Get-ChildItem -Recurse -File (Join-Path $target "plugins")) {
        $text = Read-Utf8 $file.FullName
        if ($file.Name -eq "plugin.toml") {
            # Optional (plugins/README.md says so), and it names the author.
            $text = [regex]::Replace($text, '(?m)^\s*author\s*=.*\r?\n', '')
        }
        Write-Utf8 $file.FullName ([regex]::Replace($text, '(?i)\bprimitive\b', 'Voxel Game'))
    }

    # The mod's manifest names its author the way a plugin's does.
    $manifest = Join-Path $target "mods/flight/mod.ron"
    $text = [regex]::Replace((Read-Utf8 $manifest), '(?m)^\s*authors\s*:.*\r?\n', '')
    Write-Utf8 $manifest ([regex]::Replace($text, '(?i)\bprimitive(_modapi)?\b', 'Voxel Game'))

    # Read it all back. A library is a program, read below with the exes.
    foreach ($file in Get-ChildItem -Recurse -File $target | Where-Object { $_.Extension -ne ".exe" -and $_.Extension -ne ".dll" }) {
        $text = Read-Utf8 $file.FullName
        foreach ($word in @("primitive", "NYukichi", "Floyd", "github.com")) {
            if ($text.IndexOf($word, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "$($file.FullName) still says '$word' -- the unbranded rules in package.ps1 need another one"
            }
        }
    }
    # The credits table is empty in this build (`brand::CREDITS`), so no
    # author's name is in an executable either -- unless it was built
    # without the feature, which is what this catches.
    foreach ($exe in Get-ChildItem -File $target -Filter *.exe) {
        $bytes = [System.Text.Encoding]::GetEncoding(28591).GetString([System.IO.File]::ReadAllBytes($exe.FullName))
        foreach ($word in @("NYukichi", "George Perry Floyd")) {
            if ($bytes.Contains($word)) { throw "$($exe.Name) contains '$word': was it built without --features unbranded?" }
        }
    }
}

$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"(.+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$name = if ($Unbranded) { "VoxelGame-$version" } else { "Primitive-$version" }
$target = Join-Path $root (Join-Path $OutDir $name)

# **The unbranded build has a target directory of its own.** It is the same
# crates with one feature more, and cargo keys its cache on features: built
# into `target`, it would rebuild the whole game with the feature, and the
# next normal release would rebuild it all again without. Two directories,
# each warm for its own build; `target-*` is already ignored by git.
$targetDir = if ($Unbranded) { Join-Path $root "target-unbranded" } else { Join-Path $root "target" }
# An array, so that "no features" is no argument at all rather than an
# empty string cargo would refuse.
$features = if ($Unbranded) { @("--features", "unbranded") } else { @() }

if (-not $SkipBuild) {
    Write-Host "building $name (release)" -ForegroundColor Cyan
    Push-Location $root
    $savedTargetDir = $env:CARGO_TARGET_DIR
    if ($Unbranded) { $env:CARGO_TARGET_DIR = $targetDir }
    try {
        # `$ErrorActionPreference = "Stop"` turns anything a native command
        # writes to stderr into a terminating error -- and cargo writes its
        # entire progress log there, so a perfectly successful build would
        # abort this script. The exit code is the only honest signal, so
        # relax the preference around the call and check that instead.
        $previous = $ErrorActionPreference
        $ErrorActionPreference = "Continue"

        # Two invocations, deliberately, not one `--workspace`.
        #
        # Cargo unifies features across a single build. The server binary
        # wants its `plugins` feature; the client asks for the server with
        # `default-features = false` precisely so the scripting engine is not
        # in the game. Build both at once and the union wins: the client
        # links a plugins-enabled server and ships rhai after all -- about
        # two megabytes of scripting engine, and a guarantee in the docs that
        # quietly stopped being true. Separate invocations resolve features
        # separately.
        cargo build --release -p primitive_client @features
        $clientCode = $LASTEXITCODE
        cargo build --release -p primitive_server @features
        $serverCode = $LASTEXITCODE
        # **The flight mod ships in the folder, built.** The owner asked for
        # `/fly` to work out of the box, and a mod is found only as a folder
        # under `mods/` beside the executable (`settings::resolve_mods_dir`)
        # holding its `mod.ron` and its library. Its own invocation for the
        # same reason as the two above: built with the client it would share
        # the client's feature resolution, which it has no business in. The
        # `flight.dll` checked in beside its source is what `cargo run` from
        # the repository finds; the package builds its own rather than trust
        # that one to be from the same API.
        cargo build --release -p flight
        $flightCode = $LASTEXITCODE
        # ServerGui+ for the server's own archive, built for a dedicated
        # server (`--features dedicated`, see `mods/servergui/README.md`): a
        # mod the game never loads, in its own invocation for the reason the
        # three above have theirs. Not for the unbranded box, which has no
        # server archive.
        $guiCode = 0
        if (-not $Unbranded) {
            cargo build --release -p servergui --features dedicated
            $guiCode = $LASTEXITCODE
        }

        $ErrorActionPreference = $previous
        if ($clientCode -ne 0) { throw "building the client failed (exit $clientCode)" }
        if ($serverCode -ne 0) { throw "building the server failed (exit $serverCode)" }
        if ($flightCode -ne 0) { throw "building the flight mod failed (exit $flightCode)" }
        if ($guiCode -ne 0) { throw "building ServerGui+ failed (exit $guiCode)" }
    } finally {
        if ($Unbranded) { $env:CARGO_TARGET_DIR = $savedTargetDir }
        Pop-Location
    }
}

# **What the player made in this folder outlives a rebuild.** The game keeps
# its worlds and its settings beside the exe, so a package run over a folder
# somebody has been playing from used to delete their worlds with the old
# build. Everything the game writes there is carried aside first and put
# back after; nothing the package ships has these names.
$playerData = @("saves", "client_settings.toml", "settings.toml", "servers.toml", "server_settings.toml", "server-settings.toml", "screenshots", "crash.log")
$keep = Join-Path ([System.IO.Path]::GetTempPath()) ("primitive-keep-" + [guid]::NewGuid())
if (Test-Path $target) {
    New-Item -ItemType Directory -Force -Path $keep | Out-Null
    foreach ($name in $playerData) {
        $path = Join-Path $target $name
        if (Test-Path $path) { Copy-Item -Recurse -Force $path (Join-Path $keep $name) }
    }
    # A running game holds its files: the removal can fail half way, and the
    # player's things go back in before the error is let through.
    try { Remove-Item -Recurse -Force $target -ErrorAction Stop } catch { $removeFailed = $_ }
}
New-Item -ItemType Directory -Force -Path $target | Out-Null
if (Test-Path $keep) {
    foreach ($name in $playerData) {
        $path = Join-Path $keep $name
        $back = Join-Path $target $name
        if (-not (Test-Path $path)) { continue }
        # Into what a failed removal left, merged, or whole where nothing was.
        if ((Test-Path $back) -and (Test-Path $path -PathType Container)) { Copy-Item -Recurse -Force (Join-Path $path "*") $back }
        else { Copy-Item -Recurse -Force $path $back }
    }
    Remove-Item -Recurse -Force $keep
}
if ($removeFailed) { throw "the old package could not be removed -- is the game running from it? $removeFailed" }

$release = Join-Path $targetDir "release"
# Built name -> shipped name. The unbranded build renames the files as well:
# an executable called `primitive_client.exe` is the title on the outside of
# the box. Nothing finds these by name -- the client runs its server
# in-process, and every settings file sits beside whichever exe was started
# -- so the rename costs nothing when the game runs.
#
# **The server goes in the game's folder only where it has no archive of its
# own.** The game ran its dedicated server from the same folder before there
# was a server archive; with one (`primitive_server_win64.zip`, below), a
# second copy in the game's zip was six megabytes the owner found there and
# took for a mistake -- the game never starts it, it runs its server
# in-process. The unbranded build has no server archive, so it keeps it.
$exes = [ordered]@{
    "primitive_client.exe"    = $(if ($Unbranded) { "voxel_game.exe" } else { "primitive_client.exe" })
}
if ($Unbranded) { $exes["primitive_server.exe"] = "voxel_game_server.exe" }
foreach ($exe in $exes.Keys) {
    Copy-Item (Join-Path $release $exe) (Join-Path $target $exes[$exe])
}

# **No `assets` folder.** Every file in it -- 424 pictures, 412
# recordings, 26 models, the font and `blocks.toml` -- is compiled into
# `primitive_client.exe` (`embedded.rs`, and tests there, in
# `audio::recorded` and in `logic::models` fail when one is not). A copy
# beside the executable was the same 4 MB a second time: 32 MB of
# unpacked release where 28 would do, for nothing the game reads
# differently. The folder is still how a resource pack works -- a file
# at `assets/textures/stone.png` beside the executable wins over the
# built-in one -- so a player who wants one makes the folder and puts
# in only what they replace, which is also the only way a pack stays
# readable when the next release changes the other four hundred files.
#
# Rejected: shipping the folder as a template to edit. A full copy of
# the defaults on disk *overrides* the defaults, so an old folder
# carried into a new release silently puts back last version's
# textures -- the resource-pack rule turns a convenience into a bug.
Copy-Item -Recurse (Join-Path $root "plugins") (Join-Path $target "plugins")
# The flight mod, as the game looks for one: `mods/flight/mod.ron` and
# the library beside it (`library: Auto` names it `flight.dll`).
$flightDir = Join-Path $target "mods/flight"
New-Item -ItemType Directory -Force -Path $flightDir | Out-Null
Copy-Item (Join-Path $root "mods/flight/mod.ron") $flightDir
Copy-Item (Join-Path $release "flight.dll") $flightDir
# GUIDE only, of the three documents: it is the one a player needs.
# README is the design log (250 KB) and CHANGELOG is the history
# (2.4 MB, and growing with every release) -- both are for whoever
# works on the game, both live in the repository, and together they
# were a tenth of the release folder. LICENSE goes because it has to.
#
# An ASCII filename on purpose. PowerShell 5.1 reads this script as the
# system codepage, so a Cyrillic literal here arrives mangled -- and a
# non-ASCII name inside a zip is a portability hazard besides. The
# document itself is still in Russian.
if ($Unbranded) {
    Write-UnbrandedDocuments $target
} else {
    Copy-Item (Join-Path $root "docs/player/GUIDE.md") $target
    foreach ($doc in @("LICENSE", "LICENSE-APACHE", "LICENSE-ASSETS", "NOTICE")) {
        Copy-Item (Join-Path $root $doc) $target
    }
}

$size = "{0:N1}" -f ((Get-ChildItem -Recurse $target | Measure-Object -Property Length -Sum).Sum / 1MB)
Write-Host "packaged $target ($size MB)" -ForegroundColor Green

if ($Zip) {
    # Named by platform rather than by version: this is the file people
    # link to and download, and a name that changes every release breaks
    # every link to it. The version is inside, in the folder name and in
    # the game's own menu.
    $zipName = if ($Unbranded) { "voxel_game_win64.zip" } else { "primitive_win64.zip" }
    $archive = Join-Path (Split-Path $target) $zipName
    if (Test-Path $archive) { Remove-Item -Force $archive }
    # The folder goes in with it, so extracting does not scatter eight
    # files into whatever directory the user happened to be in.
    Compress-Archive -Path $target -DestinationPath $archive
    $mb = "{0:N1}" -f ((Get-Item $archive).Length / 1MB)
    Write-Host "wrote $archive ($mb MB)" -ForegroundColor Green
}

# **The server on its own**, for whoever runs one and does not play on that
# machine: the server, its plugins, ServerGui+ (on: see below) and the papers. A server admin downloading the
# whole game for one executable in it was downloading a 30 MB client to run
# a 6 MB server, and had no ServerGui+ at all.
if ($Zip -and -not $Unbranded) {
    $serverName = "Primitive-Server-$version"
    $server = Join-Path (Split-Path $target) $serverName
    if (Test-Path $server) { Remove-Item -Recurse -Force $server }
    New-Item -ItemType Directory -Force -Path $server | Out-Null
    Copy-Item (Join-Path $release "primitive_server.exe") $server
    Copy-Item -Recurse (Join-Path $root "plugins") (Join-Path $server "plugins")
    $guiDir = Join-Path $server "mods/servergui"
    New-Item -ItemType Directory -Force -Path $guiDir | Out-Null
    foreach ($file in @("rustmod.ron", "README.md")) { Copy-Item (Join-Path $root "mods/servergui/$file") $guiDir }
    Copy-Item (Join-Path $release "servergui.dll") $guiDir
    # **The window on from the first start.** The mod writes its switch off
    # the first time and says where it is in one line of the log; the owner
    # ran this archive, saw no window and took the mod for broken. A Windows
    # archive is run on a machine with a screen by whoever sits at it, and
    # the window opens no port: on is the right first state. A machine with
    # no screen still gets one line and nothing else (`[servergui] no
    # window`).
    [System.IO.File]::WriteAllLines((Join-Path $guiDir "servergui.toml"), [string[]]@(
        "# ServerGui+: a window with the whole server in it -- console, settings,",
        "# players, graphs, plugins, backups, editors -- for whoever sits at this",
        "# machine. It opens no network port and is reachable from nowhere else;",
        "# it has the console's rights. Set to false and restart to run without it.",
        "enabled = true"
    ), (New-Object System.Text.UTF8Encoding $false))
    Copy-Item (Join-Path $root "docs/player/GUIDE.md") $server
    foreach ($doc in @("LICENSE", "LICENSE-APACHE", "LICENSE-ASSETS", "NOTICE")) { Copy-Item (Join-Path $root $doc) $server }
    $serverArchive = Join-Path (Split-Path $target) "primitive_server_win64.zip"
    if (Test-Path $serverArchive) { Remove-Item -Force $serverArchive }
    Compress-Archive -Path $server -DestinationPath $serverArchive
    $mb = "{0:N1}" -f ((Get-Item $serverArchive).Length / 1MB)
    Write-Host "wrote $serverArchive ($mb MB)" -ForegroundColor Green
}
