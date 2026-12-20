# Sound assets

Page-turn foley clips from Pixabay's **Large Pamphlet Paper Foley** series by
[floraphonic](https://pixabay.com/users/floraphonic-38928062/), used under the
[Pixabay Content License](https://pixabay.com/service/license-summary/).
Each clip is converted to mono 44.1 kHz 16-bit PCM WAV, trimmed to the audible
swish, and peak-normalized to about -1.5 dBFS.

| File | Source | Duration |
| --- | --- | --- |
| `page-turn-1.wav` | [Large Pamphlet Paper Foley 1](https://pixabay.com/sound-effects/film-special-effects-large-pamphlet-paper-foley-1-195978/) | ~0.44 s |
| `page-turn-2.wav` | [Large Pamphlet Paper Foley 2](https://pixabay.com/sound-effects/film-special-effects-large-pamphlet-paper-foley-2-195977/) | ~0.84 s |
| `page-turn-3.wav` | [Large Pamphlet Paper Foley 3](https://pixabay.com/sound-effects/film-special-effects-large-pamphlet-paper-foley-3-195980/) | ~0.52 s |
| `page-turn-4.wav` | [Large Pamphlet Paper Foley 4](https://pixabay.com/sound-effects/film-special-effects-large-pamphlet-paper-foley-4-195979/) | ~0.51 s |
| `page-turn-5.wav` | [Large Pamphlet Paper Foley 5](https://pixabay.com/sound-effects/film-special-effects-large-pamphlet-paper-foley-5-195983/) | ~0.70 s |

Embedded by `platform/desktop/src/audio.rs`; one variant is picked at random per
page turn, avoiding immediate repeats.
