#!/usr/bin/env bash
# Builds a release and lays out a folder ready to tar and hand to someone.
# The Linux/macOS twin of package.ps1 -- see that file for why the
# settings files are deliberately *not* included.
#
#   ./package.sh            -> dist/Primitive-<version>
#   ./package.sh --tar      -> also dist/primitive_linux64.tar.gz
#   ./package.sh --mac      -> dist/primitive_macos.zip: Primitive.app and the
#                              server, each one binary for Intel and Apple
#                              Silicon both (run on a Mac, with both targets)

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"
name="Primitive-$version"
target="$root/dist/$name"

# **The Mac: one archive for both kinds of Mac.** Two builds, one a target,
# joined by `lipo` into universal binaries, so the friend with an Intel
# MacBook and the one with an M-series download the same file and nobody
# has to know which chip they have. Built on a Mac (GitHub's runner), never
# cross-compiled from here: Apple's linker and SDK are on a Mac and nowhere
# else.
if [ "${1:-}" = "--mac" ]; then
    echo "building $name (release, x86_64 and aarch64)"
    for arch in x86_64-apple-darwin aarch64-apple-darwin; do
        (cd "$root" && cargo build --release --target "$arch" -p primitive_client)
        (cd "$root" && cargo build --release --target "$arch" -p primitive_server)
    done
    out="$root/dist/mac"
    rm -rf "$out"
    app="$out/Primitive.app/Contents"
    mkdir -p "$app/MacOS" "$app/Resources" "$out/server"
    lipo -create -output "$app/MacOS/primitive_client"         "$root/target/x86_64-apple-darwin/release/primitive_client"         "$root/target/aarch64-apple-darwin/release/primitive_client"
    lipo -create -output "$out/server/primitive_server"         "$root/target/x86_64-apple-darwin/release/primitive_server"         "$root/target/aarch64-apple-darwin/release/primitive_server"
    # **Started from Finder, a program's working directory is `/`**, which
    # nobody may write to -- and the game keeps its settings and its saves in
    # the working directory, as the zip and the tarball do beside the
    # binary. So the bundle's executable is this launcher: it goes to the
    # Mac's own place for an application's data and starts the game there.
    # Rejected: the saves beside the binary inside the bundle, which a
    # signed or moved app may not write into and an update replaces whole.
    cat > "$app/MacOS/Primitive" <<'LAUNCH'
#!/bin/sh
data="$HOME/Library/Application Support/Primitive"
mkdir -p "$data" && cd "$data" && exec "$(dirname "$0")/primitive_client" "$@"
LAUNCH
    chmod +x "$app/MacOS/Primitive"
    cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Primitive</string>
    <key>CFBundleDisplayName</key><string>Primitive: Stone to Iron</string>
    <key>CFBundleIdentifier</key><string>com.primitive.game</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleExecutable</key><string>Primitive</string>
    <key>CFBundleIconFile</key><string>Primitive</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
    # The kiln, the game's own icon (`texture::ICON_FILE`), at every size the
    # Finder asks for. `sips` smooths as it scales; a crisp large icon wants
    # a picture drawn at that size, which is a job for the art, not this.
    icons="$out/Primitive.iconset"
    mkdir -p "$icons"
    for size in 16 32 128 256 512; do
        sips -s format png -z "$size" "$size" "$root/assets/textures/ui/app_icon.png" --out "$icons/icon_${size}x${size}.png" >/dev/null
        double=$((size * 2))
        sips -s format png -z "$double" "$double" "$root/assets/textures/ui/app_icon.png" --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$icons" -o "$app/Resources/Primitive.icns"
    rm -rf "$icons"
    cp -r "$root/plugins" "$out/server/plugins"
    cp "$root/docs/player/GUIDE.md" "$root/LICENSE" "$root/LICENSE-APACHE" "$root/LICENSE-ASSETS" "$root/NOTICE" "$out/"
    # **Signed ad hoc, by nobody.** An Apple Silicon Mac runs nothing
    # unsigned, and the lipo and the launcher are edits after the linker's
    # own signature; an ad hoc one says "this is the file that was built"
    # and nothing about who built it. The first launch still needs a right
    # click and Open (Gatekeeper's "unidentified developer"), which the
    # release notes say; a real signature is an Apple developer account.
    codesign --force --deep -s - "$out/Primitive.app"
    codesign --force -s - "$out/server/primitive_server"
    archive="$root/dist/primitive_macos.zip"
    rm -f "$archive"
    # `ditto`, not `zip`: it keeps the bundle's permissions and the
    # signature's extended attributes, which a plain zip drops.
    (cd "$out" && ditto -c -k --sequesterRsrc . "$archive")
    echo "wrote $archive ($(du -h "$archive" | cut -f1))"
    exit 0
fi

echo "building $name (release)"
# Two invocations, not one `--workspace`: cargo unifies features across a
# single build, and the client asks for the server without its `plugins`
# feature precisely so the scripting engine stays out of the game binary.
# Built together, the union wins and the client ships rhai anyway.
(cd "$root" && cargo build --release -p primitive_client)
(cd "$root" && cargo build --release -p primitive_server)

rm -rf "$target"
mkdir -p "$target"

for exe in primitive_client primitive_server; do
    cp "$root/target/release/$exe" "$target/"
done

# No `assets` folder and no README or CHANGELOG: the assets are compiled
# into the client, and a loose copy would both double them and override
# the next release's -- see package.ps1 for the whole argument.
cp -r "$root/plugins" "$target/plugins"
cp "$root/docs/player/GUIDE.md" "$root/LICENSE" "$root/LICENSE-APACHE" "$root/LICENSE-ASSETS" "$root/NOTICE" "$target/"

echo "packaged $target ($(du -sh "$target" | cut -f1))"

if [ "${1:-}" = "--tar" ]; then
    # Named by platform rather than by version, exactly as the Windows
    # script names its zip: this is the file people link to and
    # download, and a name that changes every release breaks every link
    # to it. The version is inside, in the folder name and in the game's
    # own menu.
    archive="$root/dist/primitive_linux64.tar.gz"
    rm -f "$archive"
    # The folder goes in with it, so extracting does not scatter eight
    # files into whatever directory the user happened to be in.
    tar -czf "$archive" -C "$root/dist" "$name"
    echo "wrote $archive ($(du -h "$archive" | cut -f1))"
fi

# **The server on its own** (package.ps1 says why). Without ServerGui+ here:
# its window wants a desktop's libraries, and the Linux machine running a
# server is most often one without a screen.
if [ "${1:-}" = "--tar" ]; then
    server="$root/dist/Primitive-Server-$version"
    rm -rf "$server"
    mkdir -p "$server"
    cp "$root/target/release/primitive_server" "$server/"
    cp -r "$root/plugins" "$server/plugins"
    cp "$root/docs/player/GUIDE.md" "$root/LICENSE" "$root/LICENSE-APACHE" "$root/LICENSE-ASSETS" "$root/NOTICE" "$server/"
    archive="$root/dist/primitive_server_linux64.tar.gz"
    rm -f "$archive"
    tar -czf "$archive" -C "$root/dist" "Primitive-Server-$version"
    echo "wrote $archive ($(du -h "$archive" | cut -f1))"
fi
