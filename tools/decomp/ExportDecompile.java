// Export every decompiled function of the current program.
//
//   analyzeHeadless <proj> <name> -import <dll> -scriptPath <dir> \
//       -postScript ExportDecompile.java <out_dir> -deleteProject
//
// Produces the layout the local tooling already reads:
//   <out_dir>/decompile-index.json      {version, target_sha256, provider, functions[]}
//   <out_dir>/functions/0x<addr>.c
//
// Java rather than Python so the run does not depend on PyGhidra being enabled.
// @category Export

import java.io.File;
import java.io.FileWriter;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.framework.Application;
import ghidra.program.model.address.AddressSetView;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionIterator;
import ghidra.util.task.ConsoleTaskMonitor;

public class ExportDecompile extends GhidraScript {

	private static String esc(String s) {
		StringBuilder b = new StringBuilder();
		for (char c : s.toCharArray()) {
			switch (c) {
				case '"':  b.append("\\\""); break;
				case '\\': b.append("\\\\"); break;
				case '\n': b.append("\\n"); break;
				case '\r': b.append("\\r"); break;
				case '\t': b.append("\\t"); break;
				default:
					if (c < 0x20) b.append(String.format("\\u%04x", (int) c));
					else b.append(c);
			}
		}
		return b.toString();
	}

	private static String sha256(byte[] data) throws Exception {
		MessageDigest md = MessageDigest.getInstance("SHA-256");
		byte[] d = md.digest(data);
		StringBuilder b = new StringBuilder();
		for (byte x : d) b.append(String.format("%02x", x));
		return b.toString();
	}

	@Override
	protected void run() throws Exception {
		String[] args = getScriptArgs();
		if (args.length < 1) {
			printerr("usage: ExportDecompile.java <out_dir>");
			return;
		}
		File outDir = new File(args[0]);
		File funcDir = new File(outDir, "functions");
		if (!funcDir.exists() && !funcDir.mkdirs()) {
			printerr("cannot create " + funcDir);
			return;
		}

		DecompInterface dec = new DecompInterface();
		dec.openProgram(currentProgram);
		ConsoleTaskMonitor monitor = new ConsoleTaskMonitor();

		StringBuilder json = new StringBuilder();
		json.append("{\n  \"version\": 1,\n  \"target_sha256\": \"")
			.append(esc(currentProgram.getExecutableSHA256())).append("\",\n");
		json.append("  \"provider\": {\"id\": \"ghidra\", \"name\": \"Ghidra\", \"version\": \"")
			.append(esc(Application.getApplicationVersion())).append("\"},\n");
		json.append("  \"layout\": \"address\",\n  \"layout_status\": \"address\",\n");
		json.append("  \"limitations\": [],\n  \"functions\": [\n");

		int written = 0, failed = 0;
		boolean first = true;
		FunctionIterator it = currentProgram.getListing().getFunctions(true);
		while (it.hasNext() && !monitor.isCancelled()) {
			Function f = it.next();
			String addr = f.getEntryPoint().toString();
			String code = null;
			try {
				DecompileResults res = dec.decompileFunction(f, 120, monitor);
				if (res != null && res.decompileCompleted() && res.getDecompiledFunction() != null) {
					code = res.getDecompiledFunction().getC();
				}
			}
			catch (Exception e) {
				code = null;
			}

			if (!first) json.append(",\n");
			first = false;

			if (code == null) {
				failed++;
				json.append("    {\"address\": \"").append(esc(addr))
					.append("\", \"name\": \"").append(esc(f.getName()))
					.append("\", \"status\": \"failed\", \"relative_path\": null, \"sha256\": null,")
					.append(" \"body\": {\"available\": false, \"ranges\": [], \"non_contiguous\": false},")
					.append(" \"limitations\": [\"decompiler returned no body\"]}");
				continue;
			}

			byte[] blob = code.getBytes(StandardCharsets.UTF_8);
			try (PrintWriter w = new PrintWriter(new FileWriter(new File(funcDir, addr + ".c")))) {
				w.print(code);
			}
			AddressSetView body = f.getBody();
			json.append("    {\"address\": \"").append(esc(addr))
				.append("\", \"name\": \"").append(esc(f.getName()))
				.append("\", \"status\": \"written\", \"relative_path\": \"functions/")
				.append(esc(addr)).append(".c\", \"sha256\": \"").append(sha256(blob))
				.append("\", \"body\": {\"available\": true, \"ranges\": [{\"start\": \"")
				.append(esc(body.getMinAddress().toString())).append("\", \"end\": \"")
				.append(esc(body.getMaxAddress().toString()))
				.append("\"}], \"non_contiguous\": ").append(body.getNumAddressRanges() > 1)
				.append("}, \"limitations\": [\"Pseudocode is Ghidra decompiler output, not original source.\"]}");
			written++;
		}

		json.append("\n  ]\n}\n");
		try (PrintWriter w = new PrintWriter(new FileWriter(new File(outDir, "decompile-index.json")))) {
			w.print(json);
		}
		println("exported " + written + " functions (" + failed + " failed) to " + outDir);
	}
}
