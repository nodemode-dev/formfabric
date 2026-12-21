# Models

formfabric ships no learned weights. A feature that needs a model offers a Download model button, and nothing is fetched until you choose it.

## The list

| Model | Used by | Size | Licence | Source |
| --- | --- | --- | --- | --- |
| `nedo-2026-12-08` | the Neural solver method ([[Draping-and-the-Solver]]) | 462,235 bytes | Apache-2.0 | github.com/zhojyu/nedo, checkpoints/2026-12-08.pt at commit `50b39c715a5ccbe2599a58eaea6a425e58de780c` |

The file is checked against its SHA-256 (`5df65e05d5b5f9247aa3b35abc78bd22505d395375afcaa14f8263476f85762a`) before it is kept; a file that does not match is deleted. Import file takes a copy you already have and accepts only that exact file. Models live in the models folder in formfabric's data folder.

Upstream trained this model on garments from HOOD and ContourCraft, motions from the VTO dataset and the SMPL body model. The SMPL model licence restricts commercial use of networks trained with it; the download dialog says so before anything is fetched. Check that your use is allowed.

## Routes

| Route | Does |
| --- | --- |
| `GET /api/models` | status of each model: present, damaged, download progress, licence and source |
| `POST /api/models/nedo/download` | starts the download (the window only); an optional `url` must be https and must still match the checksum |
| `POST /api/models/nedo/import` | the body is the file; kept only if it matches the checksum |
| `DELETE /api/models/nedo` | removes the file |

The engine finds the folder through `FFB_MODELS_DIR`, which the service sets at start. The checkpoint is read by formfabric's own reader (`ffb-neural`), which understands only the plain data PyTorch writes for weights and never runs code from the file.

## Data packs

Body data comes the same way: nothing is fetched until you ask. The form3d data packs are tar archives published by formai-binaries, each checked against the SHA-256 in the record formfabric carries before it is unpacked into `packs/` in the data folder; an archive with a path outside its one top folder, a link or a device entry is refused.

| Pack | Record | Used by | Size | Licence |
| --- | --- | --- | --- | --- |
| `form3d-bodies` 0.3.0 | `native/form3d-bodies.json` | the library bodies, evaluated from shape values ([[Bodies-and-Placement]]) | 143,667,200 bytes | MPFB2 assets CC0-1.0, Momentum Human Rig Apache-2.0 (the pack's `NOTICE.md`) |
| `form3d-motion` 0.1.0 | `native/form3d-motion.json` | the garment motion check's clips, retargeted by form3d's `frg-motion` ([[Bodies-and-Placement]]); `./formfabric packs motion` or the Body drawer's Garment checks | 85,340,160 bytes | Microsoft Rocketbox clips MIT (the pack's `NOTICE.md`, and `NOTICE.md` here) |

| Route | Does |
| --- | --- |
| `GET /api/packs` | each pack: version, size, SHA-256, whether it is installed, its folder and download progress |
| `POST /api/packs/{name}/download` | downloads, checks and unpacks the pack (the window only) |
| `DELETE /api/packs/{name}` | removes the unpacked pack |

`./formfabric packs bodies` does the same from a terminal (`--archive PATH`, or `FORM3D_BODIES_ARCHIVE`, takes a local copy, still checked). The engine finds the folder through `FFB_PACKS_DIR`, which the service sets at start, else `packs/` under `FORMFABRIC_DATA_DIR` or `~/Formfabric`, and only uses a pack whose stamp matches its record.
