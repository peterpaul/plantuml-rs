// Per-entity limitFinder probe: reports each cluster/node/edge's drawing-tree
// min/max (same LimitFinder SvekResult uses) so we can identify which entity
// produces the extreme coordinates.
//
// Usage: java -Djava.awt.headless=true -cp <jar>:<classes> EntityProbe <fixture.puml>

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Path;
import java.util.HashSet;

import net.atmp.CucaDiagram;
import net.sourceforge.plantuml.FileFormat;
import net.sourceforge.plantuml.FileFormatOption;
import net.sourceforge.plantuml.klimt.UTranslate;
import net.sourceforge.plantuml.klimt.drawing.LimitFinder;
import net.sourceforge.plantuml.klimt.drawing.font.StringBounderEmbeddedFont;
import net.sourceforge.plantuml.klimt.font.StringBounder;
import net.sourceforge.plantuml.klimt.geom.MinMax;
import net.sourceforge.plantuml.klimt.shape.TextBlock;
import net.sourceforge.plantuml.security.SFile;
import net.sourceforge.plantuml.svek.BaseFile;
import net.sourceforge.plantuml.svek.Cluster;
import net.sourceforge.plantuml.svek.DotStringFactory;
import net.sourceforge.plantuml.svek.SvekEdge;
import net.sourceforge.plantuml.svek.SvekNode;

public class EntityProbe {

	static MinMax probe(Runnable draw) {
		LimitFinder lf = LimitFinder.create(null, false);
		draw.run();
		return lf.getMinMax();
	}

	public static void main(String[] args) throws Exception {
		Path input = Path.of(args[0]);
		CucaDiagram diagram = ReferenceDriver.loadCucaDiagram(input);
		StringBounder bounder = new StringBounderEmbeddedFont(FileFormat.SVG);

		BaseFile baseFile = new BaseFile(new SFile("/tmp/probe.puml"));
		ReferenceDriver.ReferenceSvekFileMaker maker = new ReferenceDriver.ReferenceSvekFileMaker(diagram, bounder,
				baseFile);
		TextBlock result = maker.getTextBlock(null, new FileFormatOption(FileFormat.SVG));
		result.calculateDimension(bounder);

		Field f = result.getClass().getDeclaredField("clusterManager");
		f.setAccessible(true);
		DotStringFactory factory = (DotStringFactory) f.get(result);
		var bibliotekon = factory.getBibliotekon();

		System.out.println("== clusters");
		for (Cluster cluster : bibliotekon.allCluster()) {
			LimitFinder lf = LimitFinder.create(bounder, false);
			cluster.drawU(lf);
			MinMax mm = lf.getMinMax();
			System.out.println("   %-30s x=[%9.3f, %9.3f] y=[%9.3f, %9.3f]".formatted(shortName(cluster),
					mm.getMinX(), mm.getMaxX(), mm.getMinY(), mm.getMaxY()));
		}
		System.out.println("== nodes");
		for (SvekNode node : bibliotekon.allNodes()) {
			LimitFinder lf = LimitFinder.create(bounder, false);
			node.getImage().drawU(lf.apply(new UTranslate(node.getMinX(), node.getMinY())));
			MinMax mm = lf.getMinMax();
			System.out.println("   %-30s x=[%9.3f, %9.3f] y=[%9.3f, %9.3f] hidden=%s".formatted(
					node.getUid(), mm.getMinX(), mm.getMaxX(), mm.getMinY(), mm.getMaxY(), node.isHidden()));
		}
		System.out.println("== edges");
		for (SvekEdge edge : bibliotekon.allLines()) {
			LimitFinder lf = LimitFinder.create(bounder, false);
			edge.setSharedIds(new HashSet<>());
			edge.drawU(lf);
			MinMax mm = lf.getMinMax();

			Field fdp = edge.getClass().getDeclaredField("dotPath");
			fdp.setAccessible(true);
			Object dp = fdp.get(edge);
			String dpInfo = "null";
			if (dp != null) {
				Method gmm = dp.getClass().getMethod("getMinMax");
				MinMax dpmm = (MinMax) gmm.invoke(dp);
				dpInfo = "dotPath x=[%.3f, %.3f]".formatted(dpmm.getMinX(), dpmm.getMaxX());
			}
			Field flt = edge.getClass().getDeclaredField("labelText");
			flt.setAccessible(true);
			Object lt = flt.get(edge);
			String ltInfo = "null";
			if (lt != null) {
				LimitFinder lf2 = LimitFinder.create(bounder, false);
				((TextBlock) lt).drawU(lf2);
				MinMax ltmm = lf2.getMinMax();
				ltInfo = "labelText x=[%.3f, %.3f]".formatted(ltmm.getMinX(), ltmm.getMaxX());
			}
			Field fly = edge.getClass().getDeclaredField("labelXY");
			fly.setAccessible(true);
			Object lxy = fly.get(edge);
			String lxyInfo = "null";
			if (lxy != null) {
				Method gp = lxy.getClass().getMethod("getPosition");
				Object pos = gp.invoke(lxy);
				Method gx = pos.getClass().getMethod("getX");
				Method gy = pos.getClass().getMethod("getY");
				lxyInfo = "labelXY (%.3f, %.3f)".formatted((Double) gx.invoke(pos), (Double) gy.invoke(pos));
			}
			System.out.println("   edge x=[%9.3f, %9.3f] y=[%9.3f, %9.3f] | %s | %s | %s".formatted(mm.getMinX(),
					mm.getMaxX(), mm.getMinY(), mm.getMaxY(), dpInfo, ltInfo, lxyInfo));
		}
	}

	static String shortName(Object o) {
		return o.getClass().getSimpleName() + "@" + Integer.toHexString(System.identityHashCode(o));
	}
}