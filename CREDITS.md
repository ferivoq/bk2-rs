# Credits

## Decoder

[codingkoala/bink2-decoder](https://github.com/codingkoala/bink2-decoder/tree/2e709c23023d0af75eead5e93cdeb4e5c19f4128)
provides the Rust container parser, video and DCT audio decoders, tables and
codec tests. This project vendors the library under the [Apache License 2.0](vendor/bink2/LICENSE).
The initial import is a separate commit. [Local changes](vendor/bink2/PATCHES.md)
cover the KB2j constant-alpha case and its regression test.

The streaming layer, seeking, packet-level audio trimming, RGBA conversion,
CLI and application tests live outside the vendored library. The conversion
uses the model measured in codingkoala's [output research](https://github.com/codingkoala/bink2-decoder/blob/2e709c23023d0af75eead5e93cdeb4e5c19f4128/docs/INFERRED.md).
See also the upstream [video specification and provenance](https://github.com/codingkoala/bink2-decoder/blob/2e709c23023d0af75eead5e93cdeb4e5c19f4128/docs/SPEC.md)
and [audio specification](https://github.com/codingkoala/bink2-decoder/blob/2e709c23023d0af75eead5e93cdeb4e5c19f4128/docs/AUDIO.md).
The upstream specification credits the codec research of Konstantin Shishkov
and Paul B Mahol.

## Background and verification

[Committee of Zero's LanguageBarrier](https://github.com/CommitteeOfZero/LanguageBarrier/blob/87d4aeff6562a5bf39597b22cf3f4069870fa428/LanguageBarrier/BinkMod.cpp)
was checked for prior Bink support. Those hooks are independent of this implementation.

Local comparisons used the Steam edition of STEINS;GATE and a small set of
reference frames from the original decoder. All game data and reference
outputs remain external. Bink is a trademark of its owner. This is an
independent project with no affiliation with the codec vendor or game publisher.
