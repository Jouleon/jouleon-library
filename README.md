# jouleon-library

Component library of Jouleon: MOSFET-like switches, IGBT switch positions with antiparallel diode and magnetic core materials, mapped to the loss parameters of `jouleon-core`, plus the datasheet import (PDF text, heuristic extractor, user-confirmed values; feature `pdf`).

Generic example parts are named `example-*`; every value of a real part carries its source (datasheet, revision, page).

## Licence

AGPL-3.0-or-later, with a commercial licence available; see
[LICENSING.md](https://github.com/jouleon/jouleon/blob/main/LICENSING.md).

Part of [Jouleon](https://github.com/jouleon/jouleon), electro-thermal loss simulation for power
electronics. Units are SI throughout (V, A, W, Ω, H, F, J, s, Hz, K/W); temperatures are in °C at
the API, temperature differences in K.
