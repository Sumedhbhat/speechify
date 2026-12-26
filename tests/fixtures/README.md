# Test clips

`clips/` holds eight short recordings of Indian-English speech, taken from [Svarah](https://huggingface.co/datasets/ai4bharat/Svarah) by AI4Bharat and used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). `clips.json` pairs each recording with its human transcript. The files are unchanged: 16 kHz mono 16-bit WAV.

# Updater fixture

`updates.json` holds a throwaway minisign public key, a small stand-in installer and that installer's signatures, made with `tauri signer generate` and `tauri signer sign --app-version <version>`. The private key was deleted after signing, so the file only lets the harness's fake release feed serve something the real updater accepts. A version without its own signature is served with another version's, which the updater must refuse. To add a version, make a new key, sign the installer for every version in the file, and replace the key and all the signatures.
