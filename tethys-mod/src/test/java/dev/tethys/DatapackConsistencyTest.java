package dev.tethys;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import org.junit.jupiter.api.Test;

/** The datapack files agree with each other and with the 1088-block-tall design (D-09, D-15). */
class DatapackConsistencyTest {
    private static JsonObject resource(String path) throws IOException {
        try (InputStream in = DatapackConsistencyTest.class.getResourceAsStream("/" + path)) {
            assertNotNull(in, "missing resource " + path);
            return JsonParser.parseReader(new InputStreamReader(in, StandardCharsets.UTF_8)).getAsJsonObject();
        }
    }

    @Test
    void dimensionTypeIs2544BlocksTallFromMinus512() throws IOException {
        JsonObject type = resource("data/tethys/dimension_type/tethys_overworld.json");
        assertEquals(-512, type.get("min_y").getAsInt());
        assertEquals(2544, type.get("height").getAsInt());
        assertEquals(2544, type.get("logical_height").getAsInt());
    }

    @Test
    void noiseSettingsMatchTheDimensionAndTurnVanillaWaterAndOresOff() throws IOException {
        JsonObject type = resource("data/tethys/dimension_type/tethys_overworld.json");
        JsonObject settings = resource("data/tethys/worldgen/noise_settings/tethys.json");
        JsonObject noise = settings.getAsJsonObject("noise");
        assertEquals(type.get("min_y").getAsInt(), noise.get("min_y").getAsInt());
        assertEquals(type.get("height").getAsInt(), noise.get("height").getAsInt());
        assertEquals(0, noise.get("height").getAsInt() % 16, "height must be a whole number of sections");
        assertEquals(64, settings.get("sea_level").getAsInt());
        assertFalse(settings.get("aquifers_enabled").getAsBoolean());
        assertFalse(settings.get("ore_veins_enabled").getAsBoolean());
    }

    @Test
    void presetOverworldStemReferencesTheTethysFiles() throws IOException {
        JsonObject stem = resource("data/tethys/worldgen/world_preset/tethys.json")
                .getAsJsonObject("dimensions")
                .getAsJsonObject("minecraft:overworld");
        assertEquals("tethys:tethys_overworld", stem.get("type").getAsString());
        JsonObject generator = stem.getAsJsonObject("generator");
        assertEquals("tethys:tethys", generator.get("type").getAsString());
        assertEquals("tethys:tethys", generator.get("settings").getAsString());
    }

    @Test
    void normalTagAddsTethysWithoutReplacingVanilla() throws IOException {
        JsonObject tag = resource("data/minecraft/tags/worldgen/world_preset/normal.json");
        JsonArray values = tag.getAsJsonArray("values");
        assertTrue(values.contains(JsonParser.parseString("\"tethys:tethys\"")));
        assertFalse(tag.has("replace"), "the tag must append, not replace");
    }

    @Test
    void vanillaDimensionTypeAndNoiseSettingsAreNotOverridden() {
        assertEquals(null, DatapackConsistencyTest.class.getResource("/data/minecraft/dimension_type"));
        assertEquals(null, DatapackConsistencyTest.class.getResource("/data/minecraft/worldgen/noise_settings"));
    }
}
