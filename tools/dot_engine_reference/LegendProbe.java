// Legend-placement probe (development tool): dumps the DecorateEntityImage chain
// dimensions/offsets for a c4 fixture, mirroring ReferenceDriver's load path.
//
// Usage: java -Djava.awt.headless=true -cp <jar>:<classes> LegendProbe <fixture.puml>

import java.lang.reflect.Field;
import java.nio.file.Path;

import net.atmp.CucaDiagram;
import net.sourceforge.plantuml.FileFormat;
import net.sourceforge.plantuml.FileFormatOption;
import net.sourceforge.plantuml.TitledDiagram;
import net.sourceforge.plantuml.klimt.drawing.font.StringBounderEmbeddedFont;
import net.sourceforge.plantuml.klimt.font.StringBounder;
import net.sourceforge.plantuml.klimt.geom.XDimension2D;
import net.sourceforge.plantuml.klimt.shape.TextBlock;
import net.sourceforge.plantuml.security.SFile;
import net.sourceforge.plantuml.svek.BaseFile;

public class LegendProbe {

	static Field field(Class<?> c, String name) {
		while (c != null) {
			try {
				return c.getDeclaredField(name);
			} catch (NoSuchFieldException e) {
				c = c.getSuperclass();
			}
		}
		return null;
	}

	static String dims(XDimension2D d) {
		return String.format("%.3f x %.3f", d.getWidth(), d.getHeight());
	}

	public static void main(String[] args) throws Exception {
		Path input = Path.of(args[0]);
		CucaDiagram diagram = ReferenceDriver.loadCucaDiagram(input);
		StringBounder bounder = new StringBounderEmbeddedFont(FileFormat.SVG);

		BaseFile baseFile = new BaseFile(new SFile("/tmp/probe.puml"));
		ReferenceDriver.ReferenceSvekFileMaker maker = new ReferenceDriver.ReferenceSvekFileMaker(diagram, bounder,
				baseFile);
		TextBlock result = maker.getTextBlock(null, new FileFormatOption(FileFormat.SVG));

		XDimension2D svekDim = result.calculateDimension(bounder);
		System.out.println("SvekResult: " + result.getClass().getSimpleName() + " dims=" + dims(svekDim));
		{
			Field f = field(result.getClass(), "minMax");
			f.setAccessible(true);
			Object mm = f.get(result);
			Field fx = field(mm.getClass(), "minX");
			Field fy = field(mm.getClass(), "minY");
			Field fxx = field(mm.getClass(), "maxX");
			Field fyy = field(mm.getClass(), "maxY");
			fx.setAccessible(true);
			fy.setAccessible(true);
			fxx.setAccessible(true);
			fyy.setAccessible(true);
			System.out.println("   minMax: x=[%s, %s] y=[%s, %s]".formatted(
					String.format("%.3f", (Double) fx.get(mm)), String.format("%.3f", (Double) fxx.get(mm)),
					String.format("%.3f", (Double) fy.get(mm)), String.format("%.3f", (Double) fyy.get(mm))));
		}

		result = ((TitledDiagram) diagram).addChrome(0, result);
		System.out.println("after addChrome: " + result.getClass().getSimpleName() + " dims="
				+ dims(result.calculateDimension(bounder)));

		TextBlock cur = result;
		int depth = 0;
		while (true) {
			XDimension2D dim = cur.calculateDimension(bounder);
			System.out.println("depth " + depth + ": " + cur.getClass().getSimpleName() + " dims=" + dims(dim));
			Field fOrig = field(cur.getClass(), "original");
			if (fOrig == null)
				break;
			fOrig.setAccessible(true);
			TextBlock orig = (TextBlock) fOrig.get(cur);
			if (orig == null)
				break;
			XDimension2D dimOrig = orig.calculateDimension(bounder);
			Field f1 = field(cur.getClass(), "text1");
			Field f2 = field(cur.getClass(), "text2");
			Field h1 = field(cur.getClass(), "horizontal1");
			Field h2 = field(cur.getClass(), "horizontal2");
			f1.setAccessible(true);
			f2.setAccessible(true);
			h1.setAccessible(true);
			h2.setAccessible(true);
			TextBlock t1 = (TextBlock) f1.get(cur);
			TextBlock t2 = (TextBlock) f2.get(cur);
			double xImage = (dim.getWidth() - dimOrig.getWidth()) / 2;
			double yImage = t1 == null ? 0 : t1.calculateDimension(bounder).getHeight();
			System.out.println("   child orig at xImage=" + String.format("%.3f", xImage) + " yImage="
					+ String.format("%.3f", yImage) + " origDims=" + dims(dimOrig));
			if (t1 != null) {
				XDimension2D d1 = t1.calculateDimension(bounder);
				double xText1;
				Object horiz1 = h1.get(cur);
				if ("CENTER".equals(String.valueOf(horiz1)))
					xText1 = (dim.getWidth() - d1.getWidth()) / 2;
				else if ("RIGHT".equals(String.valueOf(horiz1)))
					xText1 = dim.getWidth() - d1.getWidth();
				else
					xText1 = 0;
				System.out.println("   text1 (" + horiz1 + ") dims=" + dims(d1) + " at (" + String.format("%.3f", xText1)
						+ ", 0)");
			}
			if (t2 != null) {
				XDimension2D d2 = t2.calculateDimension(bounder);
				double xText2;
				Object horiz2 = h2.get(cur);
				if ("CENTER".equals(String.valueOf(horiz2)))
					xText2 = (dim.getWidth() - d2.getWidth()) / 2;
				else if ("RIGHT".equals(String.valueOf(horiz2)))
					xText2 = dim.getWidth() - d2.getWidth();
				else
					xText2 = 0;
				System.out.println("   text2 (" + horiz2 + ") dims=" + dims(d2) + " at ("
						+ String.format("%.3f", xText2) + ", " + String.format("%.3f", yImage + dimOrig.getHeight())
						+ ")");
			}
			cur = orig;
			depth++;
		}
	}
}