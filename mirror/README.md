# The hosted mirror (LAN stage 4)

The hotel's cloud copy: a small headless server the Developer runs on the
hotel's own hosting. Machines join it over the internet exactly as they
join a LAN host, with the same join code and the same handshake.

## Run it

Download `macsuite-mirror.exe` from a CI run's artifacts (or build it:
`cargo build --release -p macsuite-mirror`). Then, on the hosting machine:

    macsuite-mirror.exe --db C:\macsuite\mirror.db --port 5177

On Linux the same binary builds with `cargo build --release -p
macsuite-mirror` and runs as `macsuite-mirror --db /var/lib/macsuite/mirror.db`.

First boot prints the JOIN CODE in a banner. That is the code every
machine pairs with; read it once and keep it.

## First join (the handover)

The mirror boots empty. On the hotel's main machine (the one holding the
real data), open the join flow, choose online, and enter the mirror's
address and its join code. That machine hands the mirror the whole hotel.
Every machine after that seeds its full copy from the mirror, and from
then on changes flow both ways in one round trip.

An empty machine cannot hand over nothing, and a mirror that already
holds a hotel refuses a second seed, so no machine can overwrite the
hotel with its own copy.

## Notes

- Keep the mirror binary on the same build as the hotel's app: the
  database schema migrates with the core crate, and a mirror behind the
  clients cannot hold their columns.
- Put the mirror behind a TLS reverse proxy (nginx or Caddy terminating
  HTTPS) before exposing it beyond your own network; the app accepts an
  https:// address as-is.
- The hotel lives in the --db file. Back that file up.
- Point machines at the mirror in the join flow (offline setup, online
  card) or, for a machine already joined elsewhere, the Developer's
  Settings sync panel.
