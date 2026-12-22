# Local changes to bink2

The library, unit tests, manifest, formatter configuration, original README and
Apache-2.0 license come from [codingkoala/bink2-decoder at 2e709c2](https://github.com/codingkoala/bink2-decoder/tree/2e709c23023d0af75eead5e93cdeb4e5c19f4128).
Other upstream materials such as the examples and specification remain in that repository.

* `src/video.rs` handles constant alpha in KB2j. In two encodes of the same
  effect, a keyframe with flags `0xff0ee000` desynchronized during alpha block
  decoding. Bit 19 suppresses alpha block decoding in our implementation.
  The high byte supplies the constant value for the output and reference plane.
  This interpretation restored slice alignment through the end in both encodes.
  Only 255 has been observed in a real constant-alpha frame so far.
* `src/e2e_tests.rs` adds a synthetic two-slice keyframe followed by a predictive
  frame. It verifies that a skipped block inherits its alpha from the keyframe.

All modifications within this directory are under Apache-2.0.
