# Onshape

Menu → Onshape moves parts and robots in both directions. It uses the documented REST API (version 17) and the API key of
the person. There is no Onshape plug-in and no server between them.

## The key

1. In Onshape: account → My account → Developer → API keys. Make a key that can read and write documents.
2. In FRCDesign: menu → Onshape, enter both parts of the key. A company has its own address, for example `team.onshape.com`.

The key stays in the key store of the system (Keychain or Credential Manager). It is not in a project, a file or the log,
and it is sent only to `*.onshape.com`, also when Onshape sends the download to another host.

## From Onshape

Paste the address of the document and choose a tab.

| Tab | What comes |
|---|---|
| Assembly | Exact solids, names, colours, places and groups. A part that is used often is one part here too |
| Parts | The same, and the part number and the mass from the density of the material |

The features of Onshape do not come: a part is a finished solid. More holes, cuts and pockets can be added to it. Joints
do not come. The mass of the parts of an assembly is unknown until a material is chosen.

## To Onshape

Onshape gets a new document with the exact solids, names, colours and groups.

- The free plan of Onshape has only public documents. A public document can be seen and copied by everyone.
- Files of makers are replaced by simple shapes, unless the person wants the real ones there. Parts that were imported
  from a STEP file are sent as they are.

## Limits

- Onshape allows a limited number of API calls each year (2,500 for free, standard and student plans on 2026-12-29).
  A transfer needs about ten. FRCDesign asks for the end of a translation more and more slowly for this reason.
- Onshape forbids automated reading of its public documents. FRCDesign reads only the document of the link that a person
  entered.
- Tested with a stand-in server that has the documented form of the answers (`tests/ui/onshape.mjs`). **Not tested with a
  real Onshape account yet.**

## STEP files

Menu → Import STEP uses the same reader: an assembly keeps its tree, names, colours and places. A file with one part gives one
part. A file that cannot be divided, for example because a product in it is mirrored, is one part, and the log tells why.
