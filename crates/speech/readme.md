# `tomori-speech`

Speech recognition and synthesis for the Tomori server, run in the server process through [sherpa-onnx](https://k2-fsa.github.io/sherpa/onnx/). Each engine runs on threads owned by this crate. Engines start when the server starts, and a failure is reported to the utterance or sentence that saw it. Nothing is retried silently. See `design/speech.md`.

- A native abort in sherpa-onnx or ONNX Runtime ends the server process.
- A Rust panic on an engine thread is caught and disables that engine: it is logged once at error level, and every open and later request fails with `Error::Stopped`. The server tells participants that recognition or synthesis is unavailable until it restarts.
- Utterances share one recognition thread and are decoded in turn. An utterance whose audio waits more than 5 seconds (`stt::BACKLOG`) to be decoded fails with `Error::Behind`, so a recognizer that cannot keep up fails visibly instead of queueing audio without bound.
- Each engine thread has a `Stopper`, which the server uses at shutdown to stop the thread and wait for it to unload its model and exit; see `design/server.md`.

| Engine | Model | Rust type |
|---|---|---|
| Streaming recognition (default) | NeMo FastConformer streaming transducer, English, 480 ms chunks, int8 | `stt::TransducerRecognizer` |
| Transcript punctuation | English CNN-BiLSTM punctuation and casing, int8 | `stt::CnnBilstmPunctuator`, applied by `stt::Punctuated` |
| Whole-clip recognition (`--speech-backend offline`) | Whisper `small.en` unless configured otherwise (`--speech-offline-model`), int8 | `stt::WhisperRecognizer`, run by `stt::OfflineRecognition` |
| Pauses in long whole-clip utterances | Silero voice activity detector | `stt::SileroVad` |
| Synthesis | Kokoro multi-language v1.0, voice 3 (`af_heart`), given phonemes from [`loqui-g2p`](https://crates.io/crates/loqui-g2p) | `tts::KokoroSynthesizer` |

The streaming recognizer decodes each utterance once, as the audio arrives, so partial words appear while the participant is still speaking and the final transcript is ready shortly after they let go. Its vocabulary has no capitals or punctuation, so `stt::Punctuated` passes each final transcript through the punctuation model on the recognition thread, and ends it with a full stop, question mark or exclamation mark. Partial transcripts stay lowercase, because punctuating them would change words already shown. Punctuation never fails an utterance: if the model fails or changes the words, the transcript is delivered as recognized, and a panic disables punctuation only, logged once. Without the punctuation model, transcripts are lowercase and unpunctuated, and the server says so when it starts. Whisper cannot stream, so the server uses it only with `--speech-backend offline`, which buffers each utterance and decodes it once it ends; it is also compared in the benchmark below.

### Long utterances offline

Whisper decodes at most 30 seconds at once. `stt::OfflineRecognition` decodes an utterance of up to 28 seconds (`stt::MAX_SEGMENT`) whole, and splits a longer one into consecutive segments with `stt::segment::cut`, decoding them in order and joining their transcripts with spaces:

- Each segment but the last ends at a point, every 10 ms in the last 10 seconds before its limit: the quietest point whose surrounding 250 ms holds no speech heard by the Silero detector. If the detector is not installed, or hears speech throughout the search or nowhere in it, the point with the least energy in its 250 ms, if that is markedly quieter than most of the search. A signal with no pause at all is cut at the limit.
- For a cut, the detector hears only the search and a second either side of it. If it fails or panics, the cut is placed by energy alone, and after a panic the detector is not used again.
- Whisper writes words for audio without speech, such as "you" for silence. Every segment is decoded, but a transcript that is only bracketed notes such as "[BLANK_AUDIO]" or "(static)" is left out, as is one of at most two words for a segment the detector hears no speech in. This applies to an utterance that fits in one segment too, so one with no speech in it, such as a press to talk by accident, is reported as an empty transcript, which the server does not send.
- Utterances that have ended take turns a segment at a time, the one that has waited longest first, so a short utterance waits for at most one segment of a long one, and two long ones alternate.
- Each utterance's sink is told its progress, as `TranscriptEvent::Progress`: `Progress::Waiting` when it ends while another is still being transcribed, before `OfflineUtterance::end` returns, or when another's segment goes before its next one; and `Progress::Transcribing` with the part and how many as each segment starts, when there are several or it waited. Every segment's end is found once its first segment is due, so that the count is exact. One transcribed at once, in one piece, is told only its outcome.
- An utterance that reaches 10 minutes (`stt::MAX_UTTERANCE`) while it is spoken is cut off there, told `Progress::Cut`, and what was said up to it is transcribed; at most 16 utterances (`stt::MAX_OPEN`) are buffered at once, so that at most 307 MB of audio is held, and one more fails at once with `Error::Busy`.

On a 32-core Linux PC, the test `transcribes_a_long_utterance_with_whisper` decodes 58.7 seconds of LibriSpeech, in three segments, with or without the detector, in about 8.6 seconds with `small.en` and 2 seconds with `tiny.en`, which the test uses, and with either model the transcripts match the reference apart from British spellings.

Kokoro reports each sentence as soon as it is generated.

### Phonemes

sherpa-onnx 2 no longer pronounces text with espeak-ng (GPL-3.0), so the server phonemizes text itself, in Rust, and gives Kokoro the phonemes, one sentence at a time, through `GenerationConfig::phoneme_codepoints`. Kokoro v1.0 was trained on the phonemes of misaki, its own G2P, and [`loqui-g2p`](https://github.com/Awakened-Labs/loqui) is a Rust port of misaki's English: spaCy's tokenization, a part-of-speech tagger, so that "read" in "I read it yesterday" is said as "red", misaki's gold and silver lexicons, stress, and numbers, money and years. A word that no lexicon or rule covers, such as "Tomori" or "Hinoki", is pronounced by a small neural model trained on misaki's lexicons, rather than dropped as sherpa-onnx's own lexicon would drop it. Its lexicons and model are embedded in the crate, so there is nothing to download, and they add about 20 MB to the server; loading them takes about a tenth of a second when synthesis starts, and phonemizing a sentence under a millisecond, or a few for one with unknown words.

Before phonemizing, `tts::english` normalizes what the agent writes and misaki reads poorly:

- times: `3:45 pm` as "three forty-five pm", `3:05` as "three oh five", `3:00` as "three o'clock", `14:00` as "fourteen hundred", and other numbers joined by colons, such as `16:9`, with a space, as misaki would otherwise leave the colon, which Kokoro reads as a pause;
- ISO dates: `2026-11-10` as "November 10th, 2026";
- numbers of four digits that cannot be years: port `8443` as "eight thousand four hundred forty-three" rather than "eighty-four forty-three"; years from 1000 to 2099 stay years;
- units after a number: `180 ms` as "180 milliseconds", and likewise `µs`, `ns`, `Hz`, `kHz`, `MHz`, `GHz`, `kB`, `MB`, `GB`, `TB`, `KiB`, `MiB`, `GiB` and `TiB`;
- code: `std::sync::mpsc` as "std sync mpsc", `speak()` as "speak", `max_tokens` as "max tokens", `Vec<u8>` as "Vec of u8", and `KokoroSynthesizer` as "Kokoro Synthesizer", while `macOS` and `iOS` stay as they are;
- names joined by hyphens: a crate or package such as `base-http`, `tokio-util` or `serde-json` is read as its words, "base H T T P", with a space for each hyphen, as people say it, so that each word is pronounced as it is alone. `loqui-g2p` guesses a run of words joined by hyphens whole with its neural model when any of its words is in no lexicon, and so read `base-http` as "based", and `tower-http` as "tower-t"; a run is divided where it would be guessed, where one of its words has a pronunciation, below, and in code, between backticks. Words it knows, such as "well-known", "push-to-talk" and "base-scheduler", are left to it, which says them as one word;
- file names, paths and addresses: `src/tts/kokoro.rs` as "src slash tts slash kokoro dot rs", with `https://` left out, while `e.g.`, `a.m.`, `50/50` and `1/2` stay as they are, and `and/or` is read "and or".

misaki itself reads money, percentages, ordinals, decimals, abbreviations such as "e.g." and "etc.", and acronyms such as "CLI" and "API". Emoji are left out; sherpa-onnx 1.13 read their names, such as "party popper". A segment with nothing to pronounce, such as an emoji alone, is silent, as code is.

#### Pronunciations

Words that `loqui-g2p` gets wrong are given their pronunciations, from [`assets/pronunciations.toml`](assets/pronunciations.toml): "README", which it spells letter by letter, is "read me"; "JSON", "YAML", "TOML" and "ONNX" are said as words; "Kokoro", "Tomori", "Silero", "serde" and "nginx" as their authors say them; and `stdout`, `rustc`, `chmod`, "TODO" and the like as people read them aloud. A key is a word, matched whole and in any case, also within punctuation and backticks, as in `` `README.md` ``; it may join words with `-`, `.` or `_`, such as `"sherpa-onnx"`, and otherwise each word of such a run is matched on its own. A value is a respelling, words that `loqui-g2p` reads correctly, such as `github = "git hub"`, or phonemes in misaki's notation between slashes, such as `readme = "/ɹˈidmi/"`, where stress must be exact. To add a word:

1. Check that `loqui-g2p` gets it wrong, by listening, or with `synthesis_benchmark --whisper small.en`, below; words it reads correctly, such as "GitHub", "OpenCode", "macOS", "iOS", "OAuth" and "crates.io", are left out.
2. Add it, preferring a respelling, and run `cargo test -p tomori-speech the_built_in_pronunciations`, which checks that every entry loads and changes what `loqui-g2p` says.

The server adds the pronunciations in `pronunciations.toml` in its state directory (`$XDG_STATE_HOME/tomori`, or `--state-directory`), in the same form, to these, preferring its own, when synthesis starts; restart it after changing them. An entry that cannot be used is left out, with a warning, as is a file that cannot be read or is not TOML; the rest are still used.

Heteronyms that misaki's tagger misreads are decided by the words next to them, in `tts::heteronyms`: "live" is "laɪv" after a form of "go" or "be", a determiner, "make it" or "is it", and before a noun it describes, such as "live log", or a hyphen, as in "live-reload", where the tagger read "go live" as "go" and a verb, as in "go see"; and "lɪv" after a subject, a modal or "to", as in "I live". "Use", "Record" and "Present" that start a sentence before their object are verbs, which the tagger read as names because they are capitalised. Elsewhere the tagger decides, as it does correctly for "read" in "Read the README, then read it again: I read it yesterday", "lives" in "the preview lives here", "close", "content", "object" and "wind". Each is given to `loqui-g2p` with misaki's markup, `[live](/lˈIv/)`.

Sentences end at `.`, `!`, `?` and `;`, as sherpa-onnx 1.13 ended them, and a sentence of at most 10 phonemes is spoken with the one before it while they have fewer than 50 together, or always if it has fewer than 5, as 1.13 joined them, so that segmentation, and the time to the first audio, are as before. A sentence of more than 400 phonemes, which sherpa-onnx would cut wherever it fell, is split after the last clause or word break within that limit. Phonemes Kokoro does not know are left out, and logged at debug level.

The phonemizer sits behind a small trait inside the crate, `tts::phonemes::Phonemizer`, so that a language pack (#103) can supply its own, such as one for Kokoro's Japanese voices. Only American English is phonemized: Kokoro's British voices, such as those the benchmark below uses, are given American phonemes, as they were given the American lexicon before.

## Speakable text

`Speakable` turns one assistant message's streaming Markdown into the document-level blocks that have closed, using base-markdown's `IncrementalParser` with GitHub Flavored Markdown. `push` and `finish` return each `Block` once, in order, with:

- its `kind` (paragraph, heading, list, block quote, table, code and so on) and its `span` in `Speakable::source`;
- its `events`, from its start to its end, including nested blocks, so that a table, code block or list can be shown or run as a unit;
- its `sentences`, the speakable text split at sentence boundaries, and long sentences at a clause or word break, so that synthesis of the first starts at once.

A block is returned only once no later text can change it:

- A paragraph or block quote followed by a blank line is returned at the blank line, and a heading or fenced code block after a blank line at the end of its last line.
- A block that follows the previous one without a blank line, such as a list, fence or heading directly after a paragraph, or a heading directly after a list, does not yet prove that the previous block ended, so both wait until the next block after them starts. A reply that opens with "Here's how:" and goes straight into a list is therefore spoken from the start only once the list has ended.
- A list may continue after a blank line, so it waits for the first line of the next block, and is returned whole.
- A table continues with every following plain line as a row, until a blank line or another kind of block.
- The last block of a message is returned when the message finishes.

`Block::span` may include trailing line endings, depending on the kind of block. The server speaks the sentences and does not use the blocks' structure yet.

Paragraph, heading, list item and block quote text is spoken, with emphasis markers removed and links read by their text. Code blocks (or `SpeakableOptions::code_notice` in their place), tables, raw HTML, images, footnote definitions and bare URLs are not. A reference or footnote definition applies only to uses in its own or a later block; an earlier use is read by its text.

## Setup

From the repository root:

```bash
bash scripts/fetch-sherpa-onnx.sh # .tools/sherpa-onnx: the native libraries, checked against a pinned SHA-256 (20 MB)
bash scripts/fetch-asr-model.sh   # .tools/asr: sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8 (130 MB) and sherpa-onnx-online-punct-en-2024-08-06 (30 MB)
bash scripts/fetch-tts-model.sh   # .tools/tts/kokoro-multi-lang-v1_0 (380 MB)
cargo run -p tomori-server-application --bin tomori-server -- --speech-root .
```

`TransducerConfig::from_root`, `PunctuationConfig::from_root`, `KokoroConfig::from_root`, `WhisperConfig::from_root` and `SileroVadConfig::from_root` expect this layout. `bash scripts/fetch-asr-model.sh whisper` also fetches Whisper `small.en` (640 MB download) and the Silero voice activity detector (`silero_vad.onnx`, 0.6 MB, checked against the digest the release publishes), for `--speech-backend offline` and the benchmark. Without the detector, the offline backend splits long utterances by loudness alone, and the server says so when it starts.

The Whisper model is a configured choice: `bash scripts/fetch-asr-model.sh whisper tiny.en` fetches `tiny.en` instead (120 MB download, 100 MB kept), `WhisperConfig::named(root, "tiny.en")` loads it from `.tools/asr/sherpa-onnx-whisper-tiny.en`, and `tomori-server --speech-backend offline --speech-offline-model tiny.en` runs it. It is smaller and faster than `small.en` and less accurate, so the server keeps `small.en` by default, and the tests use `tiny.en`. The scripts pin `small.en` and `tiny.en`, keeping only the int8 files the server loads.

The scripts check each model against pinned SHA-256 digests every time they run, including one already installed or restored from a cache, and fetch again any that does not match: the release's digest of each archive where it publishes one, and the digests of the files extracted from it.

## Building and linking

The `sherpa-onnx` crate links prebuilt sherpa-onnx and ONNX Runtime libraries from the sherpa-onnx GitHub release that matches the crate version. Its build script would download them itself without checking a checksum, so the build instead uses only the archive that `scripts/fetch-sherpa-onnx.sh` has downloaded and verified:

- The script pins the SHA-256 of the static library archive for macOS (arm64 and x86_64) and Linux (x86_64 and aarch64), downloads the one for this machine into `.tools/sherpa-onnx`, and refuses an archive that does not match. Run it again after changing the pinned version.
- `.cargo/config.toml` sets `SHERPA_ONNX_ARCHIVE_DIR` to `.tools/sherpa-onnx`, so the build script copies the archive from there instead of downloading. If the archive is missing, the build fails with `SHERPA_ONNX_ARCHIVE_DIR does not contain expected archive: …`; run the script.
- The build script unpacks the archive into `target/sherpa-onnx-prebuilt` (about 90 MB) and links whatever it finds there on later builds without checking it again. The script unpacks the verified archive into the workspace's target directory, as `cargo metadata` reports it, unless it is already there beside its copy, replacing any other copy; it does not rely on the build script running again, which a target directory restored from a cache does not. To be sure the libraries were built from the verified archive, delete `target/sherpa-onnx-prebuilt` and build again.
- An environment variable overrides the setting in `.cargo/config.toml`: setting `SHERPA_ONNX_ARCHIVE_DIR` yourself uses another directory, and setting `SHERPA_ONNX_LIB_DIR` links the libraries in that directory instead, as for CUDA below. Neither is checked. Cargo reads `.cargo/config.toml` from the directory it runs in, so build from inside the repository: `cargo build --manifest-path` run from elsewhere ignores the setting and lets the build script download an unchecked archive.

Outside this repository, such as when a project depends on `tomori-speech` or `tomori-server` from crates.io, or runs `cargo install tomori-server-application`, this repository's `.cargo/config.toml` does not apply. Set `SHERPA_ONNX_ARCHIVE_DIR` to a directory holding the archive that [`scripts/fetch-sherpa-onnx.sh`](https://github.com/base-rs/tomori/blob/main/scripts/fetch-sherpa-onnx.sh) has verified, or the `sherpa-onnx` build script downloads the archive from GitHub without checking it. On docs.rs, it downloads and links nothing.

This crate has no build script of its own: the archive is found only through `SHERPA_ONNX_ARCHIVE_DIR`, so nothing assumes a Tomori checkout. A project of its own, such as a server built on `tomori-server`, gets the same verified libraries this way:

1. Copy `scripts/fetch-sherpa-onnx.sh` from the Tomori release whose `tomori-speech` it depends on, such as the tag `v0.2.0`, into its own repository's `scripts/` folder, unchanged. The script works in the directory above its own, which must hold the project's Cargo manifest, and needs `curl`, `python3` and `tar`, besides `sha256sum` or `shasum`: it downloads into that directory's `.tools/sherpa-onnx`, refuses an archive whose SHA-256 is not the one it pins, and unpacks the verified archive into the target directory that `cargo metadata` reports there, in place of an unverified copy. The version it pins is the `sherpa-onnx` version this crate pins, so a copy from another release may fetch libraries this crate does not link.
2. Add the same setting to the project's own `.cargo/config.toml`:

   ```toml
   [env]
   SHERPA_ONNX_ARCHIVE_DIR = { value = ".tools/sherpa-onnx", relative = true }
   ```
3. Run `bash scripts/fetch-sherpa-onnx.sh` before building, as here, and in its CI.

Without the script, download the archive the script names for the machine, `sherpa-onnx-v2.0.1-PLATFORM-static-lib.tar.bz2` from `https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.1/`, check it against the SHA-256 the script pins for it, and set `SHERPA_ONNX_ARCHIVE_DIR` to the directory holding it. The script is the only place the digests are kept.

By default the libraries are linked statically and run on the CPU, so `tomori-server` needs no extra shared libraries at run time:

- macOS (arm64 or x86_64): links `libc++` and the Foundation framework from the system.
- Linux (x86_64 or aarch64): links `libstdc++`, `libm`, `libpthread` and `libdl`.

The `sherpa-onnx` dependency is pinned to 2.0.1, the version whose libraries the script verifies. From 2.0, sherpa-onnx links no espeak-ng or piper-phonemize, which 1.13 linked statically, so the server is no longer bound by their GPL-3.0; it phonemizes text itself, as above. The test `the_server_links_sherpa_onnx_without_espeak_ng` in `tomori-server-application` checks the built server for espeak-ng's functions. The Kokoro archive that `scripts/fetch-tts-model.sh` fetches still contains `espeak-ng-data` and the lexicons, which the server no longer reads.

### CUDA on Linux

The GPU build of sherpa-onnx is published only as shared libraries. To use it:

1. Run `bash scripts/fetch-sherpa-onnx.sh cuda`, which downloads, verifies and unpacks `sherpa-onnx-v2.0.1-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-linux-x64-gpu.tar.bz2` into `.tools/sherpa-onnx` and prints its `lib` directory. It needs CUDA 12 and cuDNN 9 installed.
2. Build with the shared libraries:

   ```bash
   SHERPA_ONNX_LIB_DIR=$PWD/.tools/sherpa-onnx/sherpa-onnx-v2.0.1-cuda-12.x-cudnn-9.x-onnxruntime1.28.2-linux-x64-gpu/lib \
   	cargo build --release -p tomori-server-application --features speech-shared
   ```

   The build script sets an rpath to that directory, so keep the libraries there, or put them on `LD_LIBRARY_PATH`.
3. Run `tomori-server --speech-root . --speech-provider cuda`. A server built without `speech-shared` refuses `--speech-provider cuda`, because its static libraries contain only the CPU provider.

The CUDA path has not been tested yet. Kokoro and the punctuation model always run on the CPU.

## Tests

```bash
bash scripts/fetch-asr-model.sh whisper tiny.en   # the recognition models the tests run
bash scripts/fetch-tts-model.sh                   # the Kokoro voices
cargo test -p tomori-speech
```

The tests that run the real engines use the models under the repository root, with Whisper `tiny.en`, and are skipped, each saying which model is missing and how to fetch it, without them. To use models installed elsewhere, set `TOMORI_SPEECH_ROOT` to the directory holding their `.tools/`. Set `TOMORI_REQUIRE_MODELS=1` to fail them instead of skipping them, as CI does: CI fetches the models with the scripts above and keeps them in its cache between runs, keyed by the scripts.

## Benchmark

`examples/recognition_benchmark.rs` compares recognizers on English clips:

- the LibriSpeech samples that come with the streaming model;
- sentences spoken by four Kokoro voices: American and British, female and male.

Streaming models are fed in real time, in 100 ms frames, as the server receives them. The real-time factor is measured by decoding each clip again, directly, as fast as possible. With `--punctuation`, final transcripts are punctuated as the server punctuates them, in both passes, so the real-time factor includes punctuation, and the time each punctuation takes is reported. Word errors ignore case and punctuation.

```bash
cargo run --release -p tomori-speech --example recognition_benchmark -- --root . \
	--model .tools/asr/sherpa-onnx-nemo-streaming-fast-conformer-transducer-en-480ms-int8 --whisper
```

Results on an Apple M4 Pro (12 cores), 11 clips totalling 55.5 seconds, measured on 1 November 2026. Other work was keeping the machine busy (load average 80–200), so the timings are pessimistic.

| Model | Word error rate | First partial | Final after release | Real-time factor | CPU seconds per audio second | Threads |
|---|---|---|---|---|---|---|
| FastConformer transducer, 480 ms (default) | 1.2% (2/163) | 0.99 s | 0.11 s (max 0.28) | 0.39 | 0.22 | 2 |
| Kroko streaming Zipformer | 7.4% (12/163) | 1.13 s | 0.01 s | 0.04 | 0.06 | 2 |
| Whisper `small.en`, whole clip | 0.6% (1/163) | about 2.6 s | 3.6 s (max 9.7) | 0.71 | 1.22 | 4 |

- **First partial:** the time from the start of the audio to the first words shown.
- **Final after release:** the time from the end of the audio to the final transcript.
- **Real-time factor:** the time to decode the audio when it is fed as fast as possible, divided by its length.
- Whisper has no streaming mode. Its first partial is estimated as one second of audio plus the time to decode it, and its final is the time to decode the whole clip.

Notes on the results:

- The FastConformer's only mistake was "week end" for "weekend". Its own transcripts are lowercase and unpunctuated; see below for punctuation.
- Kroko dropped the last word or two of several clips.
- NVIDIA's larger Nemotron 0.6B streaming model punctuates, but needed about 3 CPU seconds per audio second here, which is too slow for real time on this CPU.

### Punctuation

Measured on the same machine on 1 November 2026, at load average 55, with `--punctuation`:

- Punctuating a final transcript took 22 ms of wall time on average (max 75 ms) under that load; on its own, the model used 7.5–9 ms of processor time for utterances of 1 to 20 words, and 12 ms for 48 words. In back-to-back runs, the mean final after release was 0.11 s with punctuation (load average 55) and 0.07 s without (load average 150), of which punctuation itself accounts for about 0.02 s and the rest is noise on this busy machine; the table above is from an earlier run.
- 6 of the 8 Kokoro sentences matched their punctuated reference exactly, such as "Can you explain why the build failed on the Linux machine yesterday?". The other two read "What is the weather, like in Tokyo this weekend?", with a stray comma; one of them also has the recognizer's "week end".
- The LibriSpeech clips came back as "After early nightfall, the yellow lamps would light up here and there the squalid quarter of the brothels." and "Yet these thoughts affected Hester Prynne less with hope than apprehension.", with the names capitalized.
- sherpa-onnx's Chinese and English CT-Transformer was faster, about 3 ms for a sentence, but writes Chinese full-width punctuation ("，", "。") and does not restore capitals, so it is not used.
- Without the probe word described in `src/stt/punctuation.rs`, the CNN-BiLSTM model left the end of most utterances unpunctuated, such as "Run the tests" and "What do you think" without its question mark.

### Synthesis

`examples/synthesis_benchmark.rs` speaks 22 segments typical of the agent's replies, with pull request numbers, times, names, Rust identifiers, file paths, a question and two paragraphs of several sentences, as the server speaks them, and reports each one's time to its first audio and real-time factor. With `--output DIR --label LABEL` it writes each as `NN-LABEL.wav`, so that two runs pair up for listening, and with `--whisper small.en` it transcribes each again, which catches words dropped or badly mispronounced.

```bash
cargo run --release -p tomori-speech --example synthesis_benchmark -- --root . --whisper small.en --output target/synthesis --label new
```

Measured on 9 November 2026 on a 32-thread AMD Ryzen 9 9950X3D under other work (load average 3 to 36), as the median of six runs of each, alternated, with Kokoro's two threads:

| Phonemes | Mean time to first audio | Real-time factor |
|---|---|---|
| sherpa-onnx 1.13.8, its lexicon and espeak-ng | 0.77 s | 0.179 |
| sherpa-onnx 2.0.1 and `loqui-g2p` | 0.70 s | 0.182 |

The first audio comes a little sooner because a segment with a semicolon, such as "Read the design doc first; I read it yesterday and it still holds.", now starts with the words before it, which 1.13 spoke together with the rest, and because emoji and `#` are no longer read aloud, as "party popper" and "hash". Whisper `small.en` heard the segments from both alike, apart from what the new phonemes say differently, units in full, ISO dates by their month, and no emoji or "hash", and from names that neither lexicon has, such as "Tomori", which it wrote "Tamari" or "Tamori".
