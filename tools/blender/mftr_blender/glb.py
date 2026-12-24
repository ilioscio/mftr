# SPDX-License-Identifier: AGPL-3.0-or-later
"""GLB post-processing: key reduction (10 §8.3) and a canonical binary layout.

The glTF exporter samples every animation channel on every frame. Linear channels whose keys
lie within tolerance of the interpolation between their neighbours are dropped (rotations by
angle, translations and scales by distance), and channels that never leave the bone's rest
value are removed: **a missing channel means "at rest"** for the runtime. The binary chunk is
then rebuilt tightly packed and 4-byte aligned, with one buffer view per distinct accessor and a
single one for all animation data (identical accessors are shared), so the output depends only on the content: the same .blend gives the
same bytes.
"""

import json
import struct

import numpy as np

ROT_TOL_DEG = 0.1
POS_TOL_M = 0.0005
SCALE_TOL = 0.001

_COMPONENT = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
_WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}


def read(path):
    with open(path, "rb") as f:
        data = f.read()
    magic, version, length = struct.unpack_from("<III", data, 0)
    assert magic == 0x46546C67 and version == 2 and length == len(data), "not a glTF 2 binary"
    jlen, jtype = struct.unpack_from("<II", data, 12)
    assert jtype == 0x4E4F534A
    doc = json.loads(data[20:20 + jlen].decode("utf-8"))
    off = 20 + jlen
    bin_chunk = b""
    if off < len(data):
        blen, btype = struct.unpack_from("<II", data, off)
        assert btype == 0x004E4942
        bin_chunk = data[off + 8:off + 8 + blen]
    return doc, bin_chunk


def _accessor_array(doc, bin_chunk, index):
    acc = doc["accessors"][index]
    view = doc["bufferViews"][acc["bufferView"]]
    dtype = np.dtype(_COMPONENT[acc["componentType"]]).newbyteorder("<")
    width = _WIDTH[acc["type"]]
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = view.get("byteStride", 0)
    if stride and stride != dtype.itemsize * width:
        rows = [np.frombuffer(bin_chunk, dtype, width, start + i * stride) for i in range(acc["count"])]
        return np.array(rows)
    return np.frombuffer(bin_chunk, dtype, acc["count"] * width, start).reshape(acc["count"], width)


def _reduce(times, values, path):
    """Greedy key reduction for one LINEAR channel. Returns the kept indices."""
    n = len(times)
    if n <= 2:
        return list(range(n))

    def ok(i, j):
        t = (times[i + 1:j] - times[i]) / (times[j] - times[i])
        a, b = values[i], values[j]
        if path == "rotation":
            if np.dot(a, b) < 0:
                b = -b
            interp = a[None, :] * (1 - t[:, None]) + b[None, :] * t[:, None]
            interp /= np.linalg.norm(interp, axis=1)[:, None]
            dots = np.abs(np.sum(interp * values[i + 1:j], axis=1)).clip(0, 1)
            return np.all(np.degrees(2 * np.arccos(dots)) <= ROT_TOL_DEG)
        interp = a[None, :] * (1 - t[:, None]) + b[None, :] * t[:, None]
        tol = POS_TOL_M if path == "translation" else SCALE_TOL
        return np.all(np.linalg.norm(interp - values[i + 1:j], axis=1) <= tol)

    kept = [0]
    i = 0
    while i < n - 1:
        j = i + 2
        while j < n and ok(i, j):
            j += 1
        kept.append(j - 1)
        i = j - 1
    # Constant channels collapse to their two end keys (or one if equal).
    return kept


def process(path):
    """Reduce animation keys and rewrite `path` with the canonical layout. Returns stats."""
    doc, bin_chunk = read(path)
    arrays = [np.array(_accessor_array(doc, bin_chunk, i)) for i in range(len(doc.get("accessors", [])))]
    before = after = dropped = 0
    nodes = doc.get("nodes", [])
    for anim in doc.get("animations", []):
        channels = []
        for ch in anim["channels"]:
            sampler = anim["samplers"][ch["sampler"]]
            times = arrays[sampler["input"]][:, 0].astype(np.float64)
            values = arrays[sampler["output"]].astype(np.float64)
            target = ch["target"]["path"]
            if sampler.get("interpolation", "LINEAR") != "LINEAR":
                # The exporter writes constant channels as two-key STEP samplers.
                if _at_rest(values, nodes[ch["target"]["node"]], target):
                    dropped += 1
                else:
                    channels.append(ch)
                continue
            keep = _reduce(times, values, target)
            before += len(times)
            if len(keep) <= 2 and _at_rest(values[keep], nodes[ch["target"]["node"]], target):
                dropped += 1
                continue
            channels.append(ch)
            after += len(keep)
            # Every channel gets its own input/output accessors after reduction.
            arrays.append(times[keep].astype(np.float32).reshape(-1, 1))
            doc["accessors"].append({"componentType": 5126, "count": len(keep), "type": "SCALAR",
                                     "min": [float(times[keep][0])], "max": [float(times[keep][-1])]})
            sampler["input"] = len(arrays) - 1
            out_acc = dict(doc["accessors"][sampler["output"]])
            out_acc.pop("bufferView", None)
            out_acc.pop("byteOffset", None)
            out_acc.pop("min", None)
            out_acc.pop("max", None)
            out_acc["count"] = len(keep)
            arrays.append(values[keep].astype(np.float32))
            doc["accessors"].append(out_acc)
            sampler["output"] = len(arrays) - 1
        # Keep only the samplers the remaining channels use, renumbered in order.
        used = sorted({c["sampler"] for c in channels})
        renum = {old: new for new, old in enumerate(used)}
        anim["samplers"] = [anim["samplers"][i] for i in used]
        for c in channels:
            c["sampler"] = renum[c["sampler"]]
        anim["channels"] = channels
    weights = _quantize_weights(doc, arrays)
    colors = _quantize_colors(doc, arrays)
    _rewrite(path, doc, arrays)
    return {"keys_before": before, "keys_after": after, "channels_at_rest_dropped": dropped, "weights_quantized": weights,
            "colors_quantized": colors}


def _quantize_colors(doc, arrays):
    """Vertex colors as normalized bytes, not shorts (4 bytes a vertex, not 8: the creator bases'
    catalog grows with every rebuilt champion). A paint region is a color of its own, told apart
    from the others at a thousandth (`mftr_forge::paint`); a 1/255 step keeps them apart, and the
    occlusion in the alpha doesn't need finer. Returns how many accessors were converted."""
    done = set()
    for mesh in doc.get("meshes", []):
        for prim in mesh["primitives"]:
            i = prim["attributes"].get("COLOR_0")
            if i is None or i in done:
                continue
            acc = doc["accessors"][i]
            if acc["componentType"] == 5123:
                c = np.asarray(arrays[i], dtype=np.float64) / 65535.0
            elif acc["componentType"] == 5126:
                c = np.asarray(arrays[i], dtype=np.float64)
            else:
                continue
            arrays[i] = np.floor(c.clip(0.0, 1.0) * 255.0 + 0.5).astype(np.uint8)
            acc["componentType"] = 5121
            acc["normalized"] = True
            acc.pop("min", None)
            acc.pop("max", None)
            done.add(i)
    return len(done)


def _quantize_weights(doc, arrays):
    """Skin weights as normalized bytes, not floats (4 bytes a vertex, not 16: a creator base
    carries a large catalog under the container cap). Each vertex's four still sum to exactly
    255: the rounding's leftover goes to its largest. A 1/255 step is far below what shows.
    Returns how many accessors were converted."""
    done = set()
    for mesh in doc.get("meshes", []):
        for prim in mesh["primitives"]:
            i = prim["attributes"].get("WEIGHTS_0")
            if i is None or i in done:
                continue
            acc = doc["accessors"][i]
            if acc["componentType"] != 5126:
                continue
            w = np.asarray(arrays[i], dtype=np.float64).clip(0.0, None)
            total = w.sum(axis=1, keepdims=True)
            empty = total[:, 0] == 0.0
            total[empty] = 1.0
            q = np.floor(w / total * 255.0 + 0.5).astype(np.int64)
            rest = np.where(empty, 0, 255 - q.sum(axis=1))
            top = np.argmax(w, axis=1)
            q[np.arange(len(q)), top] += rest
            arrays[i] = q.clip(0, 255).astype(np.uint8)
            acc["componentType"] = 5121
            acc["normalized"] = True
            acc.pop("min", None)
            acc.pop("max", None)
            done.add(i)
    return len(done)


def _at_rest(values, node, path):
    if path == "rotation":
        rest = np.array(node.get("rotation", [0, 0, 0, 1]), dtype=np.float64)
        dots = np.abs(values @ rest).clip(0, 1)
        return bool(np.all(np.degrees(2 * np.arccos(dots)) <= ROT_TOL_DEG))
    if path == "translation":
        rest = np.array(node.get("translation", [0, 0, 0]), dtype=np.float64)
        return bool(np.all(np.linalg.norm(values - rest, axis=1) <= POS_TOL_M))
    if path == "scale":
        rest = np.array(node.get("scale", [1, 1, 1]), dtype=np.float64)
        return bool(np.all(np.linalg.norm(values - rest, axis=1) <= SCALE_TOL))
    return False


def _rewrite(path, doc, arrays):
    # Drop accessors nothing references any more, then lay out one view per accessor.
    used = set()
    for mesh in doc.get("meshes", []):
        for prim in mesh["primitives"]:
            used.update(prim["attributes"].values())
            if "indices" in prim:
                used.add(prim["indices"])
            for target in prim.get("targets", []):
                used.update(target.values())
    for skin in doc.get("skins", []):
        if "inverseBindMatrices" in skin:
            used.add(skin["inverseBindMatrices"])
    # Animation data goes last, in one view: a view for each of a champion's thousand samplers
    # would be 35 KB of JSON.
    moving = set()
    for anim in doc.get("animations", []):
        for s in anim["samplers"]:
            moving.update((s["input"], s["output"]))
    moving -= used
    shared = None
    remap = {}
    seen = {}

    blob = bytearray()
    views, accessors = [], []
    for old in sorted(used) + sorted(moving):
        acc = dict(doc["accessors"][old])
        dtype = np.dtype(_COMPONENT[acc["componentType"]]).newbyteorder("<")
        data = np.ascontiguousarray(arrays[old], dtype=dtype).tobytes()
        key = (acc["componentType"], acc["type"], acc.get("normalized", False), data)
        if key in seen:
            remap[old] = seen[key]
            continue
        seen[key] = remap[old] = len(accessors)
        while len(blob) % 4:
            blob.append(0)
        if old in moving:
            if shared is None:
                shared = len(views)
                views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": 0})
            view = views[shared]
            acc["byteOffset"] = len(blob) - view["byteOffset"]
            acc["bufferView"] = shared
            blob += data
            view["byteLength"] = len(blob) - view["byteOffset"]
            accessors.append(acc)
            continue
        view = {"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)}
        old_view = doc["bufferViews"][acc["bufferView"]] if "bufferView" in acc else {}
        if "target" in old_view:
            view["target"] = old_view["target"]
        blob += data
        acc.pop("byteOffset", None)
        acc["bufferView"] = len(views)
        views.append(view)
        accessors.append(acc)
    while len(blob) % 4:
        blob.append(0)

    for mesh in doc.get("meshes", []):
        for prim in mesh["primitives"]:
            prim["attributes"] = {k: remap[v] for k, v in prim["attributes"].items()}
            if "indices" in prim:
                prim["indices"] = remap[prim["indices"]]
            if "targets" in prim:
                prim["targets"] = [{k: remap[v] for k, v in t.items()} for t in prim["targets"]]
    for skin in doc.get("skins", []):
        if "inverseBindMatrices" in skin:
            skin["inverseBindMatrices"] = remap[skin["inverseBindMatrices"]]
    for anim in doc.get("animations", []):
        for s in anim["samplers"]:
            s["input"], s["output"] = remap[s["input"]], remap[s["output"]]
    doc["accessors"] = accessors
    doc["bufferViews"] = views
    doc["buffers"] = [{"byteLength": len(blob)}]

    js = json.dumps(doc, separators=(",", ":"), ensure_ascii=True).encode("utf-8")
    js += b" " * ((4 - len(js) % 4) % 4)
    out = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(blob))
    out += struct.pack("<II", len(js), 0x4E4F534A) + js
    out += struct.pack("<II", len(blob), 0x004E4942) + bytes(blob)
    with open(path, "wb") as f:
        f.write(out)
