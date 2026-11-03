// Writes a GLB without meshopt compression and without quantized attributes. The native 3D engine of the
// app (Filament) cannot read EXT_meshopt_compression, three.js could.
//
//   node decode.mjs <input.glb> <output.glb>
import { NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS, EXTMeshoptCompression, KHRMeshQuantization } from '@gltf-transform/extensions';
import { dequantize, prune } from '@gltf-transform/functions';
import { MeshoptDecoder } from 'meshoptimizer';

const [input, output] = process.argv.slice(2);
await MeshoptDecoder.ready;
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ 'meshopt.decoder': MeshoptDecoder });
const doc = await io.read(input);
await doc.transform(dequantize(), prune());
doc.createExtension(EXTMeshoptCompression).dispose();
doc.createExtension(KHRMeshQuantization).dispose();
await io.write(output, doc);
console.log(`${output}: ${doc.getRoot().listExtensionsUsed().map((e) => e.extensionName).join(', ')}`);
