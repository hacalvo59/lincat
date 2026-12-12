#!/bin/sh
# Diferencial del generador de LINCAT: el mismo dibujo y proceso en un commit viejo y en el
# árbol de trabajo actual → el G-code tiene que ser idéntico byte a byte.
#
#   apps/cam/aplicacion/herramientas/diferencial/correr.sh [commit_viejo=HEAD] [casos=400]
#   TOLERANCIA=1 …/correr.sh …  → acepta números que difieren a lo sumo esas unidades del
#   último decimal (mismas palabras, mismo orden) y lo reporta.
#
# Arma un worktree del commit viejo y renombra TODOS sus paquetes `rustgraph-*` a
# `rustgraph-*-viejo` (con el mismo nombre de biblioteca), con sus dependencias entre ellos
# apuntando a los -viejo; así cargo puede tener los dos árboles en un mismo programa, que se
# compila contra los dos y se corre.
set -e
VIEJO=${1:-HEAD}
CASOS=${2:-400}
AQUI=$(cd "$(dirname "$0")" && pwd)
LC=${LINCAT:-$AQUI/../../../../..}
LC=$(cd "$LC" && pwd)
TMP=$(mktemp -d)
trap 'git -C "$LC" worktree remove --force "$TMP/viejo" 2>/dev/null; git -C "$LC" worktree prune; rm -rf "$TMP"' EXIT
git -C "$LC" worktree add -f "$TMP/viejo" "$VIEJO" >/dev/null 2>&1
# Todos los Cargo.toml de paquetes del árbol viejo (el de la raíz es solo el workspace).
find "$TMP/viejo" -name Cargo.toml -not -path "*/target/*" | while read -r f; do
    grep -q '^\[package\]' "$f" || continue
    nombre=$(sed -n 's/^name = "\(rustgraph-[a-z0-9_-]*\)"$/\1/p' "$f" | head -1)
    if [ -n "$nombre" ]; then
        lib=$(echo "$nombre" | tr '-' '_')
        sed -i "0,/^name = \"$nombre\"/s//name = \"$nombre-viejo\"/" "$f"
        if grep -q '^\[lib\]' "$f"; then
            # El nombre de la biblioteca, si la sección no lo trae.
            awk -v lib="$lib" '/^\[lib\]/ { print; if ((getline l) > 0) { if (l !~ /^name =/) print "name = \"" lib "\""; print l }; next } { print }' "$f" > "$f.tmp"
            mv "$f.tmp" "$f"
        else
            printf '\n[lib]\nname = "%s"\n' "$lib" >> "$f"
        fi
    fi
    # Las dependencias entre paquetes del árbol, a los -viejo.
    sed -i 's|^\(rustgraph-[a-z0-9_-]*\) = { path = "\([^"]*\)" }|\1 = { package = "\1-viejo", path = "\2" }|' "$f"
done
mkdir -p "$TMP/dif/src"
cp "$AQUI/src/main.rs" "$TMP/dif/src/"
cat > "$TMP/dif/Cargo.toml" <<TOML
[package]
name = "diferencial"
version = "0.1.0"
edition = "2021"
[dependencies]
nuevo = { package = "rustgraph-cam", path = "$LC/apps/cam/biblioteca" }
viejo = { package = "rustgraph-cam-viejo", path = "$TMP/viejo/apps/cam/biblioteca" }
[profile.release]
opt-level = 3
debug-assertions = true
overflow-checks = true
[workspace]
TOML
cd "$TMP/dif"
echo "viejo: $(git -C "$LC" rev-parse --short "$VIEJO")  nuevo: árbol de trabajo de $LC"
CARGO_TARGET_DIR="$TMP/target" cargo run --release -q -- "$CASOS" "${TOLERANCIA:-0}"
