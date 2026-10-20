import java.io.ByteArrayOutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import net.sourceforge.plantuml.FileFormat;
import net.sourceforge.plantuml.FileFormatOption;
import net.sourceforge.plantuml.SourceStringReader;
import net.sourceforge.plantuml.error.PSystemError;

/** Development-only benchmark of the official PlantUML library. */
public final class PlantUmlBench {
    private static volatile int consumed;
    private static final FileFormatOption SVG = new FileFormatOption(FileFormat.SVG);

    private static byte[] render(String source) throws Exception {
        // A new reader/model and output buffer per render, never a reused rendered diagram.
        SourceStringReader reader = new SourceStringReader(source);
        if (reader.getBlocks().size() != 1 || reader.getBlocks().get(0).getDiagram() instanceof PSystemError) {
            throw new IllegalArgumentException("Expected exactly one valid diagram");
        }
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        if (reader.outputImage(output, SVG) == null) {
            throw new IllegalStateException("No generated diagram");
        }
        return output.toByteArray();
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 4) throw new IllegalArgumentException("warmups samples output-dir source...");
        int warmups = Integer.parseInt(args[0]);
        int samples = Integer.parseInt(args[1]);
        Path directory = Path.of(args[2]);
        for (int i = 3; i < args.length; i++) {
            Path path = Path.of(args[i]);
            String source = Files.readString(path);
            for (int j = 0; j < warmups; j++) consumed = render(source).length;
            long[] timings = new long[samples];
            byte[] output = null;
            for (int j = 0; j < samples; j++) {
                long start = System.nanoTime();
                output = render(source);
                timings[j] = System.nanoTime() - start;
                consumed = output.length;
            }
            String name = path.getFileName().toString().replace(".puml", "");
            Files.write(directory.resolve(name + "-java.svg"), output);
            long[] sorted = timings.clone();
            Arrays.sort(sorted);
            double median = (sorted[(samples - 1) / 2] / 2.0) + (sorted[samples / 2] / 2.0);
            long p95 = sorted[(int)Math.ceil(samples * 0.95) - 1];
            System.out.printf(java.util.Locale.ROOT,
                "{\"engine\":\"java\",\"stage\":\"warm-library\",\"case\":\"%s\",\"warmups\":%d,\"median_ns\":%.1f,\"p95_ns\":%d,\"output_bytes\":%d,\"samples_ns\":%s}%n",
                name, warmups, median, p95, output.length, Arrays.toString(timings));
        }
    }
}
