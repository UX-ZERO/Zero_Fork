# A workspace source holding only `crates`' files and every other member's manifest, so editing
# those members leaves a build of `crates` unchanged. Cargo still loads each member, so `stub`
# gives the bare ones an empty library before the build.
{ lib }:

{
  source =
    extra: crates:
    lib.fileset.toSource {
      root = ../.;
      fileset = lib.fileset.unions (
        [
          ../Cargo.toml
          ../Cargo.lock
          (lib.fileset.fileFilter (file: file.name == "Cargo.toml") ../crates)
        ]
        ++ extra
        ++ map (crate: ../crates + "/${crate}") crates
      );
    };

  stub = ''
    for manifest in crates/*/Cargo.toml; do
      member=''${manifest%/Cargo.toml}
      [ -e "$member/src" ] || { mkdir "$member/src" && : > "$member/src/lib.rs"; }
    done
  '';
}
