# Credits

- The files in `recordings/` (piano, xylophone, bells, trumpet, cymbal) are short excerpts from the
  [University of Iowa Musical Instrument Samples](https://theremin.music.uiowa.edu/MIS.html) by
  Lawrence Fritts, Electronic Music Studios, which "may be downloaded and used for any projects,
  without restrictions". `sounds/` holds trimmed and levelled versions (`tools/gen-sounds.sh`).
- The spoken names in `sounds/` were made with Eleven v4 on Higgsfield, in the voices Gracie, Pixie and Archie
  (English), and Gracie and Leo (Italian)
  (`tools/gen-voices.py`; `tools/gen-sounds.sh` makes simpler ones with the `phonon` model in [Ollama](https://ollama.com)).
- `pictures/` were drawn by `examples/draw-pictures.rs`.
- The guitar, bass, harp, drums, bongos, handpan and maracas are not recordings: `src/synth.rs` simulates them, after Karplus and
  Strong's plucked string and Perry Cook's shaker model; the drums add up the pitches of a round skin.
