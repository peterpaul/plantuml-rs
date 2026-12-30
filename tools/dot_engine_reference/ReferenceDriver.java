// Reference driver for the dot-engine parity fixtures (development tool only).
//
// Compiles against the pinned repo-root plantuml.jar (1.2026.10, SHA-256 verified by
// tools/dot_engine_reference.py) and produces, for one PlantUML input file:
//
//   (a) the svek DOT string Java produced, byte-for-byte as DotStringFactory.createDotString
//       emitted it — captured through a driver-controlled BaseFile trace (getSvg writes the
//       exact string to basefile.getTraceFile("svek.dot")); the CLI -debugsvek naming is not
//       relied on, because it varies with the output stream's basefile;
//   (b) the reference SVG, rendered by the same TextBlockExporter path the CLI uses, with
//       StringBounderEmbeddedFont(FileFormat.SVG) forced in place of the AWT bounder that
//       FileFormat.getDefaultStringBounder selects on a plain JVM.
//
// Seam (see tests/reference/dot-engine/EVIDENCE.md): FileFormatOption has no bounder seam, so
// the driver (1) subclasses CucaDiagramFileMaker — public abstract class, public constructor —
// mirroring CucaDiagramFileMakerSvek.getTextBlock with the injected bounder, and (2) builds a
// real TextBlockExporter via its public builder and replaces its private stringBounder field
// (reflection; the jar is on the classpath, so the unnamed-module rules allow it). The jar is
// never modified; both reflection points fail loudly if the pinned jar ever changes shape.
//
// Usage:
//   javac -cp plantuml.jar -d <classes-dir> tools/dot_engine_reference/ReferenceDriver.java
//   java -Djava.awt.headless=true -cp plantuml.jar:<classes-dir> ReferenceDriver <input.puml> <out-dir>
//       writes <out-dir>/<stem>.dot and <out-dir>/<stem>.svg
//   java -Djava.awt.headless=true -cp plantuml.jar:<classes-dir> ReferenceDriver --metrics <out-file>
//       writes measured widths for the fixed probe string set (font-metrics cross-check)
//
// Graphviz is pinned through the GRAPHVIZ_DOT environment variable (or system property),
// honored by GraphvizRuntimeEnvironment. Output format is explicit (FileFormat.SVG): the
// jar's own CLI defaults to PNG.

import java.io.IOException;
import java.io.OutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import net.atmp.CucaDiagram;
import net.sourceforge.plantuml.BlockUml;
import net.sourceforge.plantuml.BlockUmlBuilder;
import net.sourceforge.plantuml.FileFormat;
import net.sourceforge.plantuml.FileFormatOption;
import net.sourceforge.plantuml.FileImageData;
import net.sourceforge.plantuml.FileSystem;
import net.sourceforge.plantuml.TitledDiagram;
import net.sourceforge.plantuml.abel.Link;
import net.sourceforge.plantuml.core.Diagram;
import net.sourceforge.plantuml.core.DiagramType;
import net.sourceforge.plantuml.crash.GraphvizCrash;
import net.sourceforge.plantuml.dot.CucaDiagramSimplifierActivity;
import net.sourceforge.plantuml.dot.CucaDiagramSimplifierState;
import net.sourceforge.plantuml.dot.DotData;
import net.sourceforge.plantuml.error.PSystemError;
import net.sourceforge.plantuml.error.PSystemUnsupported;
import net.sourceforge.plantuml.klimt.color.ColorMapper;
import net.sourceforge.plantuml.klimt.color.HColor;
import net.sourceforge.plantuml.klimt.drawing.font.StringBounderEmbeddedFont;
import net.sourceforge.plantuml.klimt.font.StringBounder;
import net.sourceforge.plantuml.klimt.font.UFont;
import net.sourceforge.plantuml.klimt.font.UFontFace;
import net.sourceforge.plantuml.klimt.font.UFontFactory;
import net.sourceforge.plantuml.klimt.shape.TextBlock;
import net.sourceforge.plantuml.klimt.shape.TextBlockUtils;
import net.sourceforge.plantuml.preproc.Defines;
import net.sourceforge.plantuml.security.SFile;
import net.sourceforge.plantuml.svek.BaseFile;
import net.sourceforge.plantuml.svek.CucaDiagramFileMaker;
import net.sourceforge.plantuml.svek.DotMode;
import net.sourceforge.plantuml.svek.DotStringFactory;
import net.sourceforge.plantuml.svek.GraphvizImageBuilder;
import net.sourceforge.plantuml.svek.IEntityImage;

public class ReferenceDriver {

	// Fixed probe string set for the font-metrics cross-check (Step 6); recorded in EVIDENCE.md.
	// Characters outside the Liberation Sans cmap are deliberately excluded: the bounder falls
	// back to a 1536-unit missing advance there, while font_metrics::measure falls back to
	// half-upem (1024) — a known, recorded divergence, not a table error.
	static final String[] PROBE_STRINGS = {
		"Hello, World! (AaBbYy09)",
		"café naïve résumé Årøblød",
		"Bold label",
	};
	static final int[] PROBE_SIZES = { 14, 17 };

	public static void main(String[] args) throws Exception {
		if (args.length == 2 && args[0].equals("--metrics")) {
			metrics(Path.of(args[1]));
			return;
		}
		if (args.length != 2) {
			System.err.println("usage: ReferenceDriver <input.puml> <out-dir>");
			System.err.println("       ReferenceDriver --metrics <out-file>");
			System.exit(2);
		}
		render(Path.of(args[0]), Path.of(args[1]));
	}

	// ------------------------------------------------------------------
	// Reference rendering
	// ------------------------------------------------------------------

	static void render(Path input, Path outDir) throws Exception {
		if (Files.notExists(input))
			throw new IOException("input not found: " + input);
		String stem = stemOf(input);
		Files.createDirectories(outDir);

		CucaDiagram diagram = loadCucaDiagram(input);
		StringBounder bounder = new StringBounderEmbeddedFont(FileFormat.SVG);

		// DOT capture: getSvg writes the exact createDotString output to this trace file.
		Path scratch = Files.createTempDirectory("dot-engine-reference");
		try {
			BaseFile baseFile = new BaseFile(new SFile(scratch.resolve(stem + ".puml").toAbsolutePath().toString()));
			ReferenceSvekFileMaker maker = new ReferenceSvekFileMaker(diagram, bounder, baseFile);
			FileFormatOption fileFormatOption = new FileFormatOption(FileFormat.SVG);

			TextBlock result = maker.getTextBlock(null, fileFormatOption);
			int status = computeStatus(diagram, result);
			result = ((TitledDiagram) diagram).addChrome(0, result);

			final HColor backColor = diagram.calculateBackColor();
			if (backColor != null)
				result = TextBlockUtils.addBackcolor(result, backColor);

			ColorMapper muted = muteColorMapper(diagram, fileFormatOption.getColorMapper());
			FileFormatOption effectiveFormat = fileFormatOption.withColorMapper(muted);

			TextBlockExporterHolder.export(result, effectiveFormat, diagram, status, bounder,
					outDir.resolve(stem + ".svg"));

			Path dotTrace = scratch.resolve(stem + "_svek.dot");
			if (Files.notExists(dotTrace))
				throw new IOException("svek DOT trace was not written: " + dotTrace);
			Files.copy(dotTrace, outDir.resolve(stem + ".dot"), StandardCopyOption.REPLACE_EXISTING);
		} finally {
			deleteTree(scratch);
		}
	}

	// ------------------------------------------------------------------
	// Diagram loading (same path as SourceStringReader(String))
	// ------------------------------------------------------------------

	static CucaDiagram loadCucaDiagram(Path input) throws IOException {
		String source = Files.readString(input, StandardCharsets.UTF_8);
		List<BlockUml> blocks = new BlockUmlBuilder(Collections.emptyList(), StandardCharsets.UTF_8,
				Defines.createEmpty(), new java.io.StringReader(source), FileSystem.getInstance().getCurrentDir(),
				"string").getBlockUmls();
		if (blocks.size() != 1)
			throw new IOException("expected exactly one @startuml block, found " + blocks.size());
		Diagram diagram = blocks.get(0).getDiagram();
		if (diagram == null)
			throw new IOException("diagram could not be created (preprocessor error?)");
		if (!(diagram instanceof CucaDiagram))
			throw new IOException("input is not a dot-backed (CucaDiagram) family: " + diagram.getClass());
		return (CucaDiagram) diagram;
	}

	// ------------------------------------------------------------------
	// svek file maker: mirror of CucaDiagramFileMakerSvek.getTextBlock with the
	// injected bounder. CucaDiagramFileMakerSvek is final and builds its bounder from
	// FileFormatOption internally, so the body is mirrored here; the mirror is pinned by
	// the jar hash verified in tools/dot_engine_reference.py.
	// ------------------------------------------------------------------

	static final class ReferenceSvekFileMaker extends CucaDiagramFileMaker {

		private final StringBounder bounder;
		private final BaseFile baseFile;

		ReferenceSvekFileMaker(CucaDiagram diagram, StringBounder bounder, BaseFile baseFile) {
			super(diagram);
			this.bounder = bounder;
			this.baseFile = baseFile;
		}

		@Override
		public TextBlock getTextBlock(List<String> dotStrings, FileFormatOption fileFormatOption)
				throws IOException, InterruptedException {
			// The dotStrings parameter is unused by CucaDiagramFileMakerSvek.getTextBlock
			// (it reads diagram.getDotStringSkek() itself); null is passed for the same reason.
			if (diagram.getDiagramType() == DiagramType.ACTIVITY)
				new CucaDiagramSimplifierActivity().simplify(diagram, bounder, DotMode.NORMAL);
			else if (diagram.getDiagramType() == DiagramType.STATE)
				new CucaDiagramSimplifierState().simplify(diagram, bounder, DotMode.NORMAL);

			final DotStringFactory dotStringFactory = new DotStringFactory(bibliotekon, clusterManager.getCurrent(),
					diagram.getDiagramType(), diagram.getSkinParam());

			final DotData dotData = new DotData(diagram, diagram.getRootGroup(), orderedLinks(), diagram.leafs(),
					diagram, diagram);

			GraphvizImageBuilder imageBuilder = new GraphvizImageBuilder(dotData, diagram.getSource(),
					diagram.getPragma(), diagram.getDiagramType().getStyleName(), DotMode.NORMAL, dotStringFactory,
					clusterManager);

			return imageBuilder.buildImage(bounder, baseFile, diagram.getDotStringSkek(), false);
		}

		// Mirror of CucaDiagramFileMakerSvek's private getOrderedLinks/addLinkNew: same
		// same-connections insertion order, which fixes edge order in the DOT string.
		private List<Link> orderedLinks() {
			final List<Link> result = new ArrayList<>();
			for (Link link : diagram.getLinks())
				addLinkNew(result, link);
			return result;
		}

		private void addLinkNew(List<Link> result, Link link) {
			for (int i = 0; i < result.size(); i++) {
				final Link other = result.get(i);
				if (other.sameConnections(link)) {
					while (i < result.size() && result.get(i).sameConnections(link))
						i++;

					if (i == result.size())
						result.add(link);
					else
						result.add(i, link);

					return;
				}
			}
			result.add(link);
		}
	}

	// ------------------------------------------------------------------
	// SVG export: mirror of UgDiagram.getExporter + TextBlockExporter, with the
	// bounder swapped. TextBlockExporter derives its bounder from FileFormatOption
	// (AWT on a plain JVM), so the private field is replaced after build().
	// ------------------------------------------------------------------

	static final class TextBlockExporterHolder {
		static void export(TextBlock result, FileFormatOption effectiveFormat, TitledDiagram diagram, int status,
				StringBounder bounder, Path svgOut) throws Exception {
			net.sourceforge.plantuml.core.TextBlockExporter exporter = net.sourceforge.plantuml.core.TextBlockExporter
					.builder(result, effectiveFormat, false) //
					.styled(diagram) //
					.status(status) //
					.build();

			Field field = net.sourceforge.plantuml.core.TextBlockExporter.class.getDeclaredField("stringBounder");
			field.setAccessible(true);
			field.set(exporter, bounder);

			try (OutputStream os = Files.newOutputStream(svgOut)) {
				exporter.exportTo(os);
			}
		}
	}

	static ColorMapper muteColorMapper(TitledDiagram diagram, ColorMapper init) throws Exception {
		Method method = TitledDiagram.class.getDeclaredMethod("muteColorMapper", ColorMapper.class);
		method.setAccessible(true);
		return (ColorMapper) method.invoke(diagram, init);
	}

	// Mirror of UgDiagram.computeStatus.
	static int computeStatus(Diagram diagram, TextBlock textBlock) {
		if (diagram instanceof PSystemUnsupported)
			return FileImageData.ERROR;
		if (diagram instanceof PSystemError)
			return FileImageData.ERROR;
		if (textBlock instanceof GraphvizCrash)
			return FileImageData.CRASH;
		if (textBlock instanceof IEntityImage && ((IEntityImage) textBlock).isCrash())
			return FileImageData.CRASH;
		return 0;
	}

	// ------------------------------------------------------------------
	// Font-metrics cross-check (Step 6)
	// ------------------------------------------------------------------

	// Emits one TSV line per (family, face, size, probe string): the bounder's measured
	// width in device units. Families: "Liberation Sans" (physical face: pure embedded
	// hmtx advances, the convention font_metrics::measure reproduces) and "SansSerif"
	// (logical font: the Windows-measured SansSerif widths table first) — recorded so
	// EVIDENCE.md documents how the bounder treats both. Faces: normal and bold.
	static void metrics(Path out) throws IOException {
		StringBounder bounder = new StringBounderEmbeddedFont(FileFormat.SVG);
		try (PrintWriter pw = new PrintWriter(
				new OutputStreamWriter(Files.newOutputStream(out), StandardCharsets.UTF_8))) {
			pw.println("family\tstyle\tsize\ttext\twidth");
			for (String family : new String[] { "Liberation Sans", "SansSerif" }) {
				for (String style : new String[] { "normal", "bold" }) {
					UFontFace face = style.equals("bold") ? UFontFace.bold() : UFontFace.normal();
					for (int size : PROBE_SIZES) {
						UFont font = UFontFactory.build(family, face, size);
						for (String text : PROBE_STRINGS) {
							double width = bounder.calculateDimension(font, text).getWidth();
							pw.println(family + "\t" + style + "\t" + size + "\t" + text + "\t" + width);
						}
					}
				}
			}
		}
	}

	// ------------------------------------------------------------------

	static String stemOf(Path path) {
		String name = path.getFileName().toString();
		int idx = name.lastIndexOf('.');
		return idx == -1 ? name : name.substring(0, idx);
	}

	static void deleteTree(Path dir) throws IOException {
		if (Files.notExists(dir))
			return;
		try (var walk = Files.walk(dir)) {
			walk.sorted(java.util.Comparator.reverseOrder()).forEach(p -> {
				try {
					Files.deleteIfExists(p);
				} catch (IOException e) {
					throw new RuntimeException(e);
				}
			});
		}
	}
}