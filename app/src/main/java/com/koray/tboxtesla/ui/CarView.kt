package com.koray.tboxtesla.ui

import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import com.google.android.filament.Skybox
import dev.romainguy.kotlin.math.Float3
import io.github.sceneview.Scene
import io.github.sceneview.environment.Environment
import io.github.sceneview.node.CubeNode
import io.github.sceneview.node.Node
import io.github.sceneview.rememberMaterialLoader
import io.github.sceneview.math.Position
import io.github.sceneview.math.Rotation
import io.github.sceneview.node.ModelNode
import io.github.sceneview.rememberCameraNode
import io.github.sceneview.rememberEngine
import io.github.sceneview.rememberEnvironmentLoader
import io.github.sceneview.rememberModelLoader

/** A car model: file in the assets, length in metres, yaw so it faces away from the camera, paint material. */
data class CarModel(val file: String, val length: Float, val yaw: Float, val paintMaterial: String?)

val CAR_MODELS = mapOf(
    "concept011" to CarModel("web/models/concept-011.glb", 4.9f, 0f, "body"),
    "concept" to CarModel("web/models/concept-car.glb", 4.95f, -90f, "paint"),
    "small" to CarModel("web/models/hatchback-sports.glb", 4.0f, 0f, null),
    "sedan" to CarModel("web/models/sedan.glb", 4.9f, 0f, null),
    "sport" to CarModel("web/models/sedan-sports.glb", 4.7f, 0f, null),
    "suv" to CarModel("web/models/suv.glb", 4.6f, 0f, null),
    "suvLarge" to CarModel("web/models/suv-luxury.glb", 5.0f, 0f, null),
    "van" to CarModel("web/models/van.glb", 5.1f, 0f, null),
)

val PAINT_RGB = mapOf(
    "silver" to 0xC7CCD6,
    "white" to 0xF0F0EE,
    "black" to 0x0E0F11,
    "blue" to 0x0D2A7A,
    "red" to 0x8C0A12,
)

/**
 * The car seen from behind and above on its road, like the left side of the screen in the car this is modelled on.
 * Road and lane lines are part of the 3D scene, the dashes run with the speed.
 */
@Composable
fun CarView(type: String, paint: String, speedKmh: Float, modifier: Modifier = Modifier) {
    Car3d(type, paint, speedKmh, modifier)
}

private const val LANE = 3.8f
private const val DASH = 3f
private const val DASH_EVERY = 9f
private const val DASH_COUNT = 14

@Composable
private fun Car3d(type: String, paint: String, speedKmh: Float, modifier: Modifier) {
    val model = CAR_MODELS[type] ?: CAR_MODELS.getValue("concept011")
    val speed by rememberUpdatedState(speedKmh)
    val engine = rememberEngine()
    val modelLoader = rememberModelLoader(engine)
    val materialLoader = rememberMaterialLoader(engine)
    val environmentLoader = rememberEnvironmentLoader(engine)
    val camera = rememberCameraNode(engine) {
        position = Position(0f, 5.2f, -11.5f)
        lookAt(Position(0f, 0f, 5.5f))
    }
    // studio light on the car, but no studio walls around it: the background stays dark
    val environment = remember(environmentLoader) {
        val hdr = environmentLoader.createHDREnvironment("web/env/studio.hdr")
        Environment(
            indirectLight = hdr?.indirectLight,
            skybox = Skybox.Builder().color(0.035f, 0.035f, 0.04f, 1f).build(engine),
        )
    }
    val car = remember(model) {
        ModelNode(modelInstance = modelLoader.createModelInstance(model.file), scaleToUnits = model.length).apply {
            rotation = Rotation(y = model.yaw)
        }
    }
    val road = remember {
        val asphalt = materialLoader.createColorInstance(android.graphics.Color.rgb(24, 25, 29), 0f, 0.95f, 0.1f)
        val paintLine = materialLoader.createColorInstance(android.graphics.Color.rgb(120, 122, 130), 0f, 0.8f, 0.2f)
        val nodes = mutableListOf<Node>()
        nodes += CubeNode(engine, size = Float3(LANE * 3, 0.02f, 220f), center = Float3(0f, -0.01f, 90f), materialInstance = asphalt)
        for (side in listOf(-1f, 1f)) {
            nodes += CubeNode(engine, size = Float3(0.14f, 0.025f, 220f), center = Float3(side * LANE * 1.5f, 0f, 90f), materialInstance = paintLine)
        }
        val dashes = mutableListOf<Node>()
        for (side in listOf(-1f, 1f)) {
            for (i in 0 until DASH_COUNT) {
                val dash = CubeNode(engine, size = Float3(0.12f, 0.025f, DASH), center = Float3(0f, 0f, 0f), materialInstance = paintLine)
                dash.position = Position(side * LANE * 0.5f, 0f, i * DASH_EVERY)
                dashes += dash
            }
        }
        nodes to dashes
    }
    LaunchedEffect(car, paint) {
        val name = model.paintMaterial ?: return@LaunchedEffect
        val rgb = PAINT_RGB[paint] ?: PAINT_RGB.getValue("silver")
        val r = ((rgb shr 16) and 0xFF) / 255f
        val g = ((rgb shr 8) and 0xFF) / 255f
        val b = (rgb and 0xFF) / 255f
        for (material in car.modelInstance.materialInstances) {
            if (material.name == name) {
                material.setParameter("baseColorFactor", r, g, b, 1f)
            }
        }
    }
    var travel = remember { floatArrayOf(0f, 0f) }
    Scene(
        modifier = modifier,
        engine = engine,
        modelLoader = modelLoader,
        materialLoader = materialLoader,
        environmentLoader = environmentLoader,
        cameraNode = camera,
        environment = environment,
        childNodes = road.first + road.second + car,
        cameraManipulator = null,
        onFrame = { frameNanos ->
            val last = travel[1]
            travel[1] = frameNanos.toFloat()
            if (last != 0f && speed > 0.5f) {
                travel[0] = (travel[0] + speed / 3.6f * (frameNanos - last) / 1e9f) % DASH_EVERY
            }
            road.second.forEachIndexed { index, dash ->
                val i = index % DASH_COUNT
                dash.position = Position(dash.position.x, 0f, i * DASH_EVERY - travel[0] - 6f)
            }
        },
    )
}
