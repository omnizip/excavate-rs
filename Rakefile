# frozen_string_literal: true

# Root shims: the oxidize-rb cross-gem action (and rake-compiler-dock
# containers) run `bundle exec rake native:<platform>` from the
# checkout root, but the gem lives in excavate-ruby/. Each shim runs
# the real task inside the gem directory and copies the built gem up
# to the root pkg/ where the workflows expect it.

require "fileutils"

GEM_DIR = "excavate-ruby"

platforms = %w[
  x86_64-linux
  aarch64-linux
  arm64-darwin
  x86_64-darwin
  x64-mingw-ucrt
  aarch64-mingw-ucrt
]

desc "Run a gem task inside excavate-ruby (rake gem_shim[tASK])"
task :gem_shim, [:task] do |_t, args|
  Dir.chdir(GEM_DIR) do
    sh "rake #{args[:task]}"
  end
  FileUtils.mkdir_p("pkg")
  Dir.glob(File.join(GEM_DIR, "pkg", "*.gem")).each do |gem_path|
    FileUtils.cp(gem_path, "pkg/")
  end
end

desc "Sync the vendored engines (delegates into excavate-ruby)"
task :"engine:sync" do
  Rake::Task[:gem_shim].invoke(:"engine:sync")
end

desc "Build the source gem for the RUBY platform"
task :"gem:native:any" do
  Rake::Task[:gem_shim].invoke(:"gem:native:any")
end

platforms.each do |platform|
  desc "Cross-build the gem for #{platform}"
  task :"gem:native:#{platform}" do
    Rake::Task[:gem_shim].invoke(:"gem:native:#{platform}")
  end

  # The oxidize-rb cross-gem action invokes `rake native:<platform>`.
  task :"native:#{platform}" => :"gem:native:#{platform}"
end

task default: :"engine:sync"
