#!/usr/bin/env python3
"""Performance benchmarks and conformance tests for Shakespeare compiler."""

import subprocess
import time
import os
import sys
import resource

SHAKESPEARE = "/Users/apple/Documents/Lipogram/shakespeare/target/debug/shakespeare"
PYTHON = "python3"
LIPGRAM_PY = "/Users/apple/Documents/Lipogram/lipogram.py"
LLVM_BIN = "/opt/homebrew/opt/llvm@20/bin"

def run_shakespeare_build(source_path, output_path, extra_args=None):
    """Build a Lipogram source file with Shakespeare."""
    cmd = [SHAKESPEARE, "build", source_path, "--output", output_path]
    if extra_args:
        cmd.extend(extra_args)
    env = os.environ.copy()
    env["PATH"] = LLVM_BIN + ":" + env.get("PATH", "")
    start = time.time()
    result = subprocess.run(cmd, capture_output=True, text=True, env=env)
    elapsed = time.time() - start
    return result, elapsed

def run_shakespeare_run(source_path):
    """Build and run with Shakespeare `run` command."""
    env = os.environ.copy()
    env["PATH"] = LLVM_BIN + ":" + env.get("PATH", "")
    start = time.time()
    result = subprocess.run([SHAKESPEARE, "run", source_path], capture_output=True, text=True, env=env)
    elapsed = time.time() - start
    return result, elapsed

def run_native(binary_path, input_data=None):
    """Run a native binary."""
    start = time.time()
    result = subprocess.run([binary_path], capture_output=True, text=True, input=input_data)
    elapsed = time.time() - start
    # Measure peak memory
    peak_kb = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    return result, elapsed, peak_kb

def run_python_reference(source_path):
    """Run the Python reference interpreter."""
    start = time.time()
    result = subprocess.run([PYTHON, LIPGRAM_PY, source_path], capture_output=True, text=True)
    elapsed = time.time() - start
    return result, elapsed

def benchmark(name, source_path, iterations=3):
    """Run a benchmark comparing Python reference vs Shakespeare native."""
    print(f"\n{'='*60}")
    print(f"Benchmark: {name}")
    print(f"{'='*60}")
    
    # Python reference
    py_result, py_time = run_python_reference(source_path)
    print(f"\nPython reference: {py_time*1000:.2f} ms")
    if py_result.returncode != 0:
        print(f"  STDERR: {py_result.stderr[:200]}")
    
    # Shakespeare compile time
    output_path = f"/tmp/bench_{name}"
    sh_result, compile_time = run_shakespeare_build(source_path, output_path)
    print(f"Shakespeare compile: {compile_time*1000:.2f} ms")
    if sh_result.returncode != 0:
        print(f"  Build failed: {sh_result.stderr[:200]}")
        return
    
    # Native execution time
    native_result, native_time, peak_mem = run_native(output_path)
    print(f"Native execution:  {native_time*1000:.2f} ms")
    print(f"Peak memory:       {peak_mem} KB")
    
    # Compare outputs
    if py_result.stdout == native_result.stdout:
        print(f"Output match:      YES")
    else:
        print(f"Output match:      NO")
        print(f"  Python:   {py_result.stdout[:200]}")
        print(f"  Native:   {native_result.stdout[:200]}")
    
    # Speedup
    if native_time > 0:
        speedup = py_time / native_time
        print(f"Speedup:           {speedup:.2f}x")
    
    # Cleanup
    if os.path.exists(output_path):
        os.unlink(output_path)

def conformance_test(name, source_path):
    """Test that Shakespeare output matches Python reference."""
    print(f"\nConformance: {name}")
    
    py_result, _ = run_python_reference(source_path)
    
    output_path = f"/tmp/conf_{name}"
    sh_result, _ = run_shakespeare_build(source_path, output_path)
    if sh_result.returncode != 0:
        print(f"  Build failed: {sh_result.stderr[:200]}")
        return False
    
    native_result, _, _ = run_native(output_path)
    
    match = py_result.stdout == native_result.stdout
    print(f"  Match: {match}")
    if not match:
        print(f"  Python:   {py_result.stdout[:200]}")
        print(f"  Native:   {native_result.stdout[:200]}")
    
    if os.path.exists(output_path):
        os.unlink(output_path)
    return match

if __name__ == "__main__":
    # Create test programs
    tests = {}
    
    # Arithmetic benchmark
    tests["arithmetic"] = "/tmp/bench_arithmetic.lip"
    with open(tests["arithmetic"], "w") as f:
        f.write("""x = 0
for i in range(100000):
    x = x + i
print(x)
""")
    
    # Function call benchmark
    tests["func_call"] = "/tmp/bench_func_call.lip"
    with open(tests["func_call"], "w") as f:
        f.write("""func fact(n):
    if n <= 1:
        return 1
    return n * fact(n - 1)

print(fact(20))
""")
    
    # Loop benchmark
    tests["loop"] = "/tmp/bench_loop.lip"
    with open(tests["loop"], "w") as f:
        f.write("""x = 0
for i in range(10000):
    x = x + 1
print(x)
""")
    
    # String benchmark
    tests["string"] = "/tmp/bench_string.lip"
    with open(tests["string"], "w") as f:
        f.write("""s = ""
for i in range(1000):
    s = s + "a"
print(len(s))
""")
    
    # Run benchmarks
    for name, path in tests.items():
        benchmark(name, path)
    
    # Run conformance tests
    print(f"\n{'='*60}")
    print("CONFORMANCE TESTS")
    print(f"{'='*60}")
    
    all_pass = True
    for name, path in tests.items():
        if not conformance_test(name, path):
            all_pass = False
    
    print(f"\nAll conformance tests: {'PASS' if all_pass else 'FAIL'}")